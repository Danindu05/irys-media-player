//! Keeps the screen on while a video plays: the screensaver, screen locking
//! and automatic suspend wait until playback pauses or stops. libmpv cannot
//! do this for Irys, as the window is not its own.
//!
//! On Linux Irys asks the desktop over D-Bus, through the
//! `org.freedesktop.ScreenSaver` service most desktops provide, or else the
//! XDG desktop portal, which a Flatpak can reach without extra permissions.
//! On Windows it sets the execution state of a thread that lives as long as
//! Irys. Either way a thread of its own makes the requests, so the UI never
//! waits on them.

use std::sync::mpsc;
use std::thread;

#[cfg(target_os = "linux")]
use desktop::Inhibitor;
#[cfg(windows)]
use win32::Inhibitor;

/// Holds the screen on while asked to.
pub struct KeepAwake {
    sender: Option<mpsc::Sender<bool>>,
    awake: bool,
}

impl KeepAwake {
    pub fn start() -> KeepAwake {
        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new().name("keep-awake".into()).spawn(move || serve(&receiver));
        let sender = match spawned {
            Ok(_) => Some(sender),
            Err(error) => {
                tracing::warn!(%error, "cannot keep the screen on during videos");
                None
            }
        };
        KeepAwake { sender, awake: false }
    }

    /// Keep the screen on, or let it sleep again. Only changes go out.
    pub fn set(&mut self, awake: bool) {
        if awake == self.awake {
            return;
        }
        self.awake = awake;
        if let Some(sender) = &self.sender {
            let _ = sender.send(awake);
        }
    }
}

/// Apply requests until Irys drops its [`KeepAwake`]. Requests that pile up
/// while the desktop answers are settled by the last one.
fn serve(receiver: &mpsc::Receiver<bool>) {
    let mut inhibitor = Inhibitor::new();
    while let Ok(awake) = receiver.recv() {
        if receiver.try_iter().last().unwrap_or(awake) {
            inhibitor.hold();
        } else {
            inhibitor.release();
        }
    }
    inhibitor.release();
}

#[cfg(target_os = "linux")]
mod desktop {
    use std::collections::HashMap;

    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedObjectPath, Value};

    use crate::APP_NAME;

    const REASON: &str = "Playing a video";
    const SCREEN_SAVER: &str = "org.freedesktop.ScreenSaver";
    const SCREEN_SAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    /// The portal's flag for keeping the session from going idle.
    const IDLE: u32 = 8;

    /// What the desktop gave Irys for keeping the screen on.
    enum Hold {
        /// A cookie from `org.freedesktop.ScreenSaver.Inhibit`.
        ScreenSaver(u32),
        /// The request handle from the portal's `Inhibit`.
        Portal(OwnedObjectPath),
    }

    #[derive(Default)]
    pub(super) struct Inhibitor {
        /// The session bus, connected when first needed.
        connection: Option<Connection>,
        hold: Option<Hold>,
        /// Whether the desktop said no before, to say so in the log once.
        refused: bool,
    }

    impl Inhibitor {
        pub(super) fn new() -> Inhibitor {
            Inhibitor::default()
        }

        pub(super) fn hold(&mut self) {
            if self.hold.is_some() {
                return;
            }
            let result = self.connection().and_then(|connection| {
                screen_saver(connection).or_else(|error| {
                    tracing::debug!(%error, "no screensaver service, asking the portal");
                    portal(connection)
                })
            });
            match result {
                Ok(hold) => {
                    tracing::debug!("keeping the screen on");
                    self.hold = Some(hold);
                }
                Err(error) if !self.refused => {
                    self.refused = true;
                    tracing::warn!(%error, "the desktop cannot keep the screen on during videos");
                }
                Err(_) => {}
            }
        }

        pub(super) fn release(&mut self) {
            let (Some(hold), Some(connection)) = (self.hold.take(), &self.connection) else {
                return;
            };
            let result = match hold {
                Hold::ScreenSaver(cookie) => connection.call_method(
                    Some(SCREEN_SAVER),
                    SCREEN_SAVER_PATH,
                    Some(SCREEN_SAVER),
                    "UnInhibit",
                    &cookie,
                ),
                Hold::Portal(handle) => connection.call_method(
                    Some(PORTAL),
                    handle.into_inner(),
                    Some("org.freedesktop.portal.Request"),
                    "Close",
                    &(),
                ),
            };
            match result {
                Ok(_) => tracing::debug!("letting the screen sleep"),
                Err(error) => tracing::warn!(%error, "cannot let the screen sleep again"),
            }
        }

        fn connection(&mut self) -> zbus::Result<&Connection> {
            let connection = match self.connection.take() {
                Some(connection) => connection,
                None => Connection::session()?,
            };
            Ok(self.connection.insert(connection))
        }
    }

    fn screen_saver(connection: &Connection) -> zbus::Result<Hold> {
        let reply = connection.call_method(
            Some(SCREEN_SAVER),
            SCREEN_SAVER_PATH,
            Some(SCREEN_SAVER),
            "Inhibit",
            &(APP_NAME, REASON),
        )?;
        Ok(Hold::ScreenSaver(reply.body().deserialize()?))
    }

    fn portal(connection: &Connection) -> zbus::Result<Hold> {
        let options = HashMap::from([("reason", Value::from(REASON))]);
        let reply = connection.call_method(
            Some(PORTAL),
            PORTAL_PATH,
            Some("org.freedesktop.portal.Inhibit"),
            "Inhibit",
            &("", IDLE, options),
        )?;
        Ok(Hold::Portal(reply.body().deserialize()?))
    }
}

#[cfg(windows)]
mod win32 {
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
    const ES_CONTINUOUS: u32 = 0x8000_0000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn SetThreadExecutionState(flags: u32) -> u32;
    }

    /// Sets the execution state of the thread it runs on, which lasts until
    /// changed or until the thread ends.
    pub(super) struct Inhibitor;

    impl Inhibitor {
        pub(super) fn new() -> Inhibitor {
            Inhibitor
        }

        pub(super) fn hold(&mut self) {
            if SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) == 0 {
                tracing::warn!("Windows cannot keep the screen on during videos");
            }
        }

        pub(super) fn release(&mut self) {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

/// Nothing to ask elsewhere.
#[cfg(not(any(target_os = "linux", windows)))]
struct Inhibitor;

#[cfg(not(any(target_os = "linux", windows)))]
impl Inhibitor {
    fn new() -> Inhibitor {
        Inhibitor
    }

    fn hold(&mut self) {}
    fn release(&mut self) {}
}
