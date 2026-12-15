//! Single instance. The first Irys to start takes a lock file and listens on
//! a local socket: a Unix socket in the user's runtime folder, or a named
//! pipe on Windows. Later launches send it their command line and exit, so
//! opening another file reuses the window that is already open.
//!
//! Only the lock decides which process serves. The system releases it when
//! that process exits, even after a crash, so a socket left behind never
//! stops a new instance from starting. The socket lives in a folder only
//! the user can enter, and the named pipe refuses remote clients.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use interprocess::ConnectWaitMode;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ConnectOptions, ListenerOptions, Name};

/// Marks a request, so a stray client is turned away at once.
const MAGIC: &[u8; 4] = b"IRYS";
const VERSION: u8 = 1;
const HEADER_LEN: usize = 9;
/// The largest request accepted, far above any real command line.
const MAX_REQUEST: usize = 1 << 20;
/// Sent back once a request has been taken.
const ACCEPTED: u8 = 0x06;
/// How long a later launch keeps trying to reach the running instance,
/// which may hold the lock but still be creating its socket.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a later launch waits for the whole exchange before giving up
/// and opening its own window.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(8);
/// Reads on the serving side, where the platform supports timeouts.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The lock file and socket name for one user's instances.
#[derive(Debug, Clone)]
pub struct Endpoint {
    lock: PathBuf,
    #[cfg(not(windows))]
    socket: PathBuf,
    #[cfg(windows)]
    pipe: String,
}

impl Endpoint {
    /// The endpoint in `dir`, or `None` when the socket path is too long
    /// for the system (`sun_path` holds 104 bytes on macOS, 108 on Linux).
    pub fn new(dir: &Path) -> Option<Endpoint> {
        let lock = dir.join("irys.lock");
        #[cfg(not(windows))]
        {
            let socket = dir.join("irys.sock");
            (socket.as_os_str().len() < 100).then_some(Endpoint { lock, socket })
        }
        #[cfg(windows)]
        {
            let pipe = pipe_name(&lock);
            Some(Endpoint { lock, pipe })
        }
    }

    fn name(&self) -> io::Result<Name<'static>> {
        #[cfg(not(windows))]
        {
            self.socket.clone().to_fs_name::<interprocess::local_socket::GenericFilePath>()
        }
        #[cfg(windows)]
        {
            self.pipe.clone().to_ns_name::<interprocess::local_socket::GenericNamespaced>()
        }
    }
}

/// Named pipes share one namespace per machine. A hash of the lock file's
/// path, which lies in the user's profile, keeps users and portable copies
/// apart.
#[cfg(any(windows, test))]
fn pipe_name(lock: &Path) -> String {
    // FNV-1a: stable across Rust versions, unlike the standard hasher.
    let hash = lock
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("irys-player-{hash:016x}")
}

/// What this launch should do.
pub enum Claim {
    /// No other instance runs: this one serves later launches.
    First(Server),
    /// The running instance took the request, so this process can exit.
    Forwarded,
    /// Run on our own: single instance is unavailable, or the running
    /// instance did not answer.
    Alone,
}

/// Become the running instance, or hand `request` to the one that is.
pub fn claim(endpoint: &Endpoint, request: &[u8]) -> Claim {
    let lock = match open_lock(&endpoint.lock) {
        Ok(lock) => lock,
        Err(error) => {
            tracing::warn!(%error, "single instance is unavailable");
            return Claim::Alone;
        }
    };
    match lock.try_lock() {
        // The lock is ours, so a socket file still there was left by an
        // instance that crashed: replace it.
        Ok(()) => {
            match endpoint.name().and_then(|name| ListenerOptions::new().name(name).try_overwrite(true).create_sync()) {
                Ok(listener) => Claim::First(Server { lock, listener }),
                Err(error) => {
                    tracing::warn!(%error, "could not listen for other launches");
                    Claim::Alone
                }
            }
        }
        Err(TryLockError::WouldBlock) => match send(endpoint, request.to_vec()) {
            Ok(()) => Claim::Forwarded,
            Err(error) => {
                tracing::warn!(%error, "the running Irys did not answer; opening a new window");
                Claim::Alone
            }
        },
        Err(TryLockError::Error(error)) => {
            tracing::warn!(%error, "single instance is unavailable");
            Claim::Alone
        }
    }
}

fn open_lock(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        create_private_dir(dir)?;
    }
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// The running instance's side: holds the lock and answers later launches.
pub struct Server {
    lock: File,
    listener: LocalSocketListener,
}

impl Server {
    /// Answer later launches on a background thread for the rest of the
    /// process. `deliver` gets each request and returns whether it was
    /// taken; it runs on a worker thread.
    pub fn serve(self, deliver: impl Fn(Vec<u8>) -> bool + Send + Sync + 'static) {
        let deliver = Arc::new(deliver);
        let spawned = thread::Builder::new().name("instance".into()).spawn(move || {
            // Released only when the process exits.
            let _lock = self.lock;
            for connection in self.listener.incoming() {
                match connection {
                    Ok(stream) => {
                        let deliver = Arc::clone(&deliver);
                        let worker = thread::Builder::new()
                            .name("instance-request".into())
                            .spawn(move || answer(stream, deliver.as_ref()));
                        if let Err(error) = worker {
                            tracing::warn!(%error, "could not answer another launch");
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not accept another launch");
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not listen for other launches");
        }
    }
}

fn answer(mut stream: LocalSocketStream, deliver: &(impl Fn(Vec<u8>) -> bool + ?Sized)) {
    // Named pipes have no timeouts; the worker thread then waits instead.
    let _ = stream.set_recv_timeout(Some(READ_TIMEOUT));
    match read_frame(&mut stream) {
        Ok(request) => {
            if deliver(request) {
                let _ = stream.write_all(&[ACCEPTED]).and_then(|()| stream.flush());
            }
        }
        Err(error) => tracing::warn!(%error, "ignored a malformed request from another launch"),
    }
}

/// Send `request` and wait for it to be taken, giving up after
/// [`ANSWER_TIMEOUT`] even where the platform has no socket timeouts.
fn send(endpoint: &Endpoint, request: Vec<u8>) -> io::Result<()> {
    let name = endpoint.name()?;
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().name("instance-send".into()).spawn(move || {
        let _ = sender.send(exchange(name, &request));
    })?;
    receiver
        .recv_timeout(ANSWER_TIMEOUT)
        .unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "no answer in time")))
}

fn exchange(name: Name<'static>, request: &[u8]) -> io::Result<()> {
    let frame = frame(request)?;
    let mut stream = connect(name)?;
    stream.write_all(&frame)?;
    stream.flush()?;
    let mut reply = [0_u8; 1];
    stream.read_exact(&mut reply)?;
    if reply[0] == ACCEPTED { Ok(()) } else { Err(io::Error::other("the request was refused")) }
}

/// Connect, retrying for a moment while the running instance creates its
/// socket.
fn connect(name: Name<'static>) -> io::Result<LocalSocketStream> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    let options = ConnectOptions::new().name(name).wait_mode(ConnectWaitMode::Timeout(CONNECT_TIMEOUT));
    loop {
        match options.connect_sync() {
            Ok(stream) => return Ok(stream),
            Err(error) if Instant::now() < deadline && is_not_ready(&error) => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error),
        }
    }
}

fn is_not_ready(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::WouldBlock)
}

fn frame(request: &[u8]) -> io::Result<Vec<u8>> {
    if request.len() > MAX_REQUEST {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the request is too large"));
    }
    let mut frame = Vec::with_capacity(HEADER_LEN + request.len());
    frame.extend_from_slice(MAGIC);
    frame.push(VERSION);
    frame.extend_from_slice(&(request.len() as u32).to_le_bytes());
    frame.extend_from_slice(request);
    Ok(frame)
}

fn read_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut header = [0_u8; HEADER_LEN];
    reader.read_exact(&mut header)?;
    let [m0, m1, m2, m3, version, l0, l1, l2, l3] = header;
    if [m0, m1, m2, m3] != *MAGIC || version != VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not an Irys request"));
    }
    let length = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
    if length > MAX_REQUEST {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the request is too large"));
    }
    let mut request = vec![0; length];
    reader.read_exact(&mut request)?;
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frames_round_trip() {
        let request = "media = [\"/films/Film.mkv\"]".as_bytes();
        let framed = frame(request).unwrap();
        assert_eq!(read_frame(&mut Cursor::new(&framed)).unwrap(), request);
        assert_eq!(read_frame(&mut Cursor::new(frame(b"").unwrap())).unwrap(), b"");
    }

    #[test]
    fn rejects_foreign_and_oversized_frames() {
        let mut foreign = frame(b"x").unwrap();
        foreign[0] = b'X';
        assert_eq!(read_frame(&mut Cursor::new(foreign)).unwrap_err().kind(), io::ErrorKind::InvalidData);

        let mut newer = frame(b"x").unwrap();
        newer[4] = VERSION + 1;
        assert!(read_frame(&mut Cursor::new(newer)).is_err());

        let mut huge = frame(b"").unwrap();
        huge[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read_frame(&mut Cursor::new(huge)).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(frame(&vec![0; MAX_REQUEST + 1]).is_err());

        let truncated = &frame(b"abc").unwrap()[..10];
        assert!(read_frame(&mut Cursor::new(truncated)).is_err());
    }

    #[test]
    fn pipe_names_differ_per_profile() {
        let first = pipe_name(Path::new(r"C:\Users\Ann\AppData\Local\Irys\irys.lock"));
        assert_eq!(first, pipe_name(Path::new(r"c:\users\ann\appdata\local\irys\IRYS.LOCK")));
        assert_ne!(first, pipe_name(Path::new(r"C:\Users\Ben\AppData\Local\Irys\irys.lock")));
        assert!(first.starts_with("irys-player-") && first.len() == "irys-player-".len() + 16);
    }

    #[test]
    fn later_launches_reach_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(dir.path()).unwrap();
        let Claim::First(server) = claim(&endpoint, b"") else { panic!("the first launch should serve") };
        let (sender, receiver) = mpsc::channel();
        let sender = std::sync::Mutex::new(sender);
        server.serve(move |request| sender.lock().unwrap().send(request).is_ok());

        for request in [&b"one"[..], b"two"] {
            assert!(matches!(claim(&endpoint, request), Claim::Forwarded));
            assert_eq!(receiver.recv_timeout(Duration::from_secs(5)).unwrap(), request);
        }
    }

    #[test]
    fn refused_requests_open_their_own_window() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(dir.path()).unwrap();
        let Claim::First(server) = claim(&endpoint, b"") else { panic!("the first launch should serve") };
        server.serve(|_| false);
        assert!(matches!(claim(&endpoint, b"request"), Claim::Alone));
    }
}
