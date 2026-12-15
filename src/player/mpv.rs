//! A safe owner of one libmpv core.
//!
//! Threading rules (see the "Threading" section of `render.h`):
//!
//! * The UI thread is also the video render thread, so it may only use the
//!   asynchronous calls here (`command_async`, `command_node_async`,
//!   `set_property_async`), plus `observe_property` and `wakeup`. Those never
//!   wait for the core and cannot deadlock against rendering.
//! * The blocking calls (`command`, the `get_*` getters) are for the event
//!   thread and for code that runs before rendering starts.
//! * `wait_event` must only ever be called from a single thread.

use std::ffi::{CString, c_char, c_int, c_void};
use std::ptr::NonNull;

use super::ffi::{self, Api, mpv_handle};
use super::node::{Node, RawNode, lossy_string};

/// Errors reported by libmpv or by the wrapper.
#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    #[error(transparent)]
    Load(#[from] ffi::LoadError),
    #[error("libmpv could not create a player instance")]
    Create,
    #[error("{context}: {message}")]
    Api { context: String, code: c_int, message: String },
    #[error("text passed to libmpv contains a NUL byte")]
    InvalidString(#[from] std::ffi::NulError),
}

impl MpvError {
    /// Whether libmpv refused an option because it does not have it: options
    /// differ between versions and with the features a library is built with.
    pub fn is_unknown_option(&self) -> bool {
        matches!(self, MpvError::Api { code: ffi::MPV_ERROR_OPTION_NOT_FOUND, .. })
    }
}

/// Format used when observing a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Flag,
    Int64,
    Double,
    String,
    Node,
}

impl Format {
    fn raw(self) -> c_int {
        match self {
            Format::Flag => ffi::MPV_FORMAT_FLAG,
            Format::Int64 => ffi::MPV_FORMAT_INT64,
            Format::Double => ffi::MPV_FORMAT_DOUBLE,
            Format::String => ffi::MPV_FORMAT_STRING,
            Format::Node => ffi::MPV_FORMAT_NODE,
        }
    }
}

/// A property value for `set_property_async`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Flag(bool),
    Int64(i64),
    Double(f64),
    String(String),
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Flag(value)
    }
}
impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Value::Int64(value)
    }
}
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Value::Double(value)
    }
}
impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::String(value.to_owned())
    }
}
impl From<String> for Value {
    fn from(value: String) -> Self {
        Value::String(value)
    }
}

/// Why a file stopped playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Eof,
    Stop,
    Quit,
    Error,
    Redirect,
    Unknown,
}

/// Severity of a libmpv log message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Fatal,
    Error,
    Warn,
    Info,
    Verbose,
}

/// An owned copy of an `mpv_event`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The wait timed out or `wakeup` was called.
    None,
    Shutdown,
    Log {
        prefix: String,
        level: LogLevel,
        text: String,
    },
    CommandReply {
        userdata: u64,
        error: Option<String>,
    },
    StartFile,
    EndFile {
        reason: EndReason,
        error: Option<String>,
    },
    FileLoaded,
    Idle,
    VideoReconfig,
    AudioReconfig,
    Seek,
    PlaybackRestart,
    PropertyChange {
        id: u64,
        name: String,
        value: Node,
    },
    QueueOverflow,
    Other(c_int),
}

/// One libmpv core. Destroying it terminates playback.
pub struct Mpv {
    handle: NonNull<mpv_handle>,
    api: &'static Api,
}

// SAFETY: the libmpv client API is thread-safe ("unless otherwise noted, all
// functions are thread-safe"). The few calls with extra threading rules are
// documented on the methods that wrap them.
unsafe impl Send for Mpv {}
// SAFETY: see above; shared references only issue thread-safe API calls.
unsafe impl Sync for Mpv {}

impl Mpv {
    /// Create an uninitialised core. Options can be set until `initialize`.
    pub fn create() -> Result<Mpv, MpvError> {
        let api = ffi::api()?;
        // SAFETY: `mpv_create` has no preconditions.
        let handle = NonNull::new(unsafe { (api.create)() }).ok_or(MpvError::Create)?;
        Ok(Mpv { handle, api })
    }

    pub(crate) fn raw(&self) -> *mut mpv_handle {
        self.handle.as_ptr()
    }

    pub(crate) fn api(&self) -> &'static Api {
        self.api
    }

    fn check(code: c_int, context: impl FnOnce() -> String) -> Result<(), MpvError> {
        if code >= 0 {
            Ok(())
        } else {
            Err(MpvError::Api { context: context(), code, message: ffi::error_string(code) })
        }
    }

    /// Set an option before `initialize`.
    pub fn set_option(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (c_name, c_value) = (CString::new(name)?, CString::new(value)?);
        // SAFETY: handle is live; both strings outlive the call.
        let code = unsafe { (self.api.set_option_string)(self.raw(), c_name.as_ptr(), c_value.as_ptr()) };
        Self::check(code, || format!("option {name}={value}"))
    }

    pub fn initialize(&self) -> Result<(), MpvError> {
        // SAFETY: handle is live and not yet initialised.
        let code = unsafe { (self.api.initialize)(self.raw()) };
        Self::check(code, || "initialising libmpv".to_owned())
    }

    /// Queue a command without waiting. Its result arrives as a
    /// `CommandReply` event carrying `userdata`. Safe on the render thread.
    pub fn command_async(&self, userdata: u64, args: &[&str]) -> Result<(), MpvError> {
        let owned = args.iter().map(|arg| CString::new(*arg)).collect::<Result<Vec<_>, _>>()?;
        let mut pointers: Vec<*const c_char> = owned.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(std::ptr::null());
        // SAFETY: as in `command`; mpv copies the arguments before returning.
        let code = unsafe { (self.api.command_async)(self.raw(), userdata, pointers.as_mut_ptr()) };
        Self::check(code, || format!("command {}", args.first().unwrap_or(&"")))
    }

    /// Queue a command given as a node (named arguments). Safe on the render
    /// thread.
    pub fn command_node_async(&self, userdata: u64, command: &Node) -> Result<(), MpvError> {
        let mut raw = RawNode::new(command)?;
        // SAFETY: handle is live; `raw` holds a valid tree for the duration
        // of the call and mpv copies it before returning.
        let code = unsafe { (self.api.command_node_async)(self.raw(), userdata, raw.as_mut_ptr()) };
        Self::check(code, || format!("command {}", command.str_field("name").unwrap_or("")))
    }

    /// Set a property without waiting. Safe on the render thread.
    pub fn set_property_async(&self, name: &str, value: impl Into<Value>) -> Result<(), MpvError> {
        let c_name = CString::new(name)?;
        let value = value.into();
        let code = match &value {
            Value::Flag(flag) => {
                let mut data = c_int::from(*flag);
                // SAFETY: handle is live; `data` matches MPV_FORMAT_FLAG and
                // is copied by mpv before the call returns.
                unsafe {
                    (self.api.set_property_async)(
                        self.raw(),
                        0,
                        c_name.as_ptr(),
                        ffi::MPV_FORMAT_FLAG,
                        (&raw mut data).cast::<c_void>(),
                    )
                }
            }
            Value::Int64(number) => {
                let mut data = *number;
                // SAFETY: as above, MPV_FORMAT_INT64.
                unsafe {
                    (self.api.set_property_async)(
                        self.raw(),
                        0,
                        c_name.as_ptr(),
                        ffi::MPV_FORMAT_INT64,
                        (&raw mut data).cast::<c_void>(),
                    )
                }
            }
            Value::Double(number) => {
                let mut data = *number;
                // SAFETY: as above, MPV_FORMAT_DOUBLE.
                unsafe {
                    (self.api.set_property_async)(
                        self.raw(),
                        0,
                        c_name.as_ptr(),
                        ffi::MPV_FORMAT_DOUBLE,
                        (&raw mut data).cast::<c_void>(),
                    )
                }
            }
            Value::String(text) => {
                let c_text = CString::new(text.as_str())?;
                let mut data = c_text.as_ptr();
                // SAFETY: as above; MPV_FORMAT_STRING takes a `char **`.
                unsafe {
                    (self.api.set_property_async)(
                        self.raw(),
                        0,
                        c_name.as_ptr(),
                        ffi::MPV_FORMAT_STRING,
                        (&raw mut data).cast::<c_void>(),
                    )
                }
            }
        };
        Self::check(code, || format!("property {name}"))
    }

    /// Read a property as a node. Blocks; never call this on the render thread.
    pub fn get_node(&self, name: &str) -> Result<Node, MpvError> {
        let c_name = CString::new(name)?;
        let mut node = std::mem::MaybeUninit::<ffi::mpv_node>::uninit();
        // SAFETY: handle is live; mpv fills `node` on success.
        let code = unsafe {
            (self.api.get_property)(self.raw(), c_name.as_ptr(), ffi::MPV_FORMAT_NODE, node.as_mut_ptr().cast())
        };
        Self::check(code, || format!("property {name}"))?;
        // SAFETY: on success mpv initialised `node` with a valid tree that we
        // copy and then release with `mpv_free_node_contents`.
        unsafe {
            let mut node = node.assume_init();
            let value = Node::from_raw(&node);
            (self.api.free_node_contents)(&raw mut node);
            Ok(value)
        }
    }

    pub fn get_string(&self, name: &str) -> Result<String, MpvError> {
        match self.get_node(name)? {
            Node::String(text) => Ok(text),
            other => Ok(format!("{other:?}")),
        }
    }

    pub fn get_f64(&self, name: &str) -> Result<f64, MpvError> {
        let value = self.get_node(name)?;
        value.as_f64().ok_or_else(|| MpvError::Api {
            context: format!("property {name}"),
            code: 0,
            message: "not a number".to_owned(),
        })
    }

    /// Ask mpv to send `PropertyChange` events (tagged with `id`) for a
    /// property. Safe on the render thread.
    pub fn observe_property(&self, id: u64, name: &str, format: Format) -> Result<(), MpvError> {
        let c_name = CString::new(name)?;
        // SAFETY: handle is live; the name outlives the call.
        let code = unsafe { (self.api.observe_property)(self.raw(), id, c_name.as_ptr(), format.raw()) };
        Self::check(code, || format!("observing {name}"))
    }

    pub fn request_log_messages(&self, min_level: &str) -> Result<(), MpvError> {
        let c_level = CString::new(min_level)?;
        // SAFETY: handle is live; the level string outlives the call.
        let code = unsafe { (self.api.request_log_messages)(self.raw(), c_level.as_ptr()) };
        Self::check(code, || "requesting log messages".to_owned())
    }

    /// Wait up to `timeout` seconds (negative: forever) for the next event.
    ///
    /// Must only be called from one thread at a time: the event memory mpv
    /// returns is only valid until the next call.
    pub fn wait_event(&self, timeout: f64) -> Event {
        // SAFETY: handle is live; the returned event is valid until the next
        // `mpv_wait_event` call, and is fully copied before this returns.
        unsafe {
            let event = (self.api.wait_event)(self.raw(), timeout);
            if event.is_null() {
                return Event::None;
            }
            convert_event(&*event)
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: the handle is live and this is its last use. Any render
        // context must already be freed; `render::VideoRenderer` holds an
        // `Arc<Mpv>`, which guarantees that ordering.
        unsafe { (self.api.terminate_destroy)(self.raw()) }
    }
}

fn error_text(code: c_int) -> Option<String> {
    (code < 0).then(|| ffi::error_string(code))
}

/// # Safety
/// `event` must be a valid event returned by `mpv_wait_event`.
unsafe fn convert_event(event: &ffi::mpv_event) -> Event {
    // SAFETY (whole function): `data` points to the struct matching
    // `event_id`, as documented in client.h, and stays valid while we copy it.
    unsafe {
        match event.event_id {
            ffi::MPV_EVENT_NONE => Event::None,
            ffi::MPV_EVENT_SHUTDOWN => Event::Shutdown,
            ffi::MPV_EVENT_LOG_MESSAGE if !event.data.is_null() => {
                let message = &*event.data.cast::<ffi::mpv_event_log_message>();
                let level = match message.log_level {
                    level if level <= ffi::MPV_LOG_LEVEL_FATAL => LogLevel::Fatal,
                    level if level <= ffi::MPV_LOG_LEVEL_ERROR => LogLevel::Error,
                    level if level <= ffi::MPV_LOG_LEVEL_WARN => LogLevel::Warn,
                    level if level <= ffi::MPV_LOG_LEVEL_INFO => LogLevel::Info,
                    _ => LogLevel::Verbose,
                };
                Event::Log {
                    prefix: lossy_string(message.prefix),
                    level,
                    text: lossy_string(message.text).trim_end().to_owned(),
                }
            }
            ffi::MPV_EVENT_COMMAND_REPLY => {
                Event::CommandReply { userdata: event.reply_userdata, error: error_text(event.error) }
            }
            ffi::MPV_EVENT_START_FILE => Event::StartFile,
            ffi::MPV_EVENT_END_FILE if !event.data.is_null() => {
                let end = &*event.data.cast::<ffi::mpv_event_end_file>();
                let reason = match end.reason {
                    ffi::MPV_END_FILE_REASON_EOF => EndReason::Eof,
                    ffi::MPV_END_FILE_REASON_STOP => EndReason::Stop,
                    ffi::MPV_END_FILE_REASON_QUIT => EndReason::Quit,
                    ffi::MPV_END_FILE_REASON_ERROR => EndReason::Error,
                    ffi::MPV_END_FILE_REASON_REDIRECT => EndReason::Redirect,
                    _ => EndReason::Unknown,
                };
                let error = if reason == EndReason::Error { error_text(end.error) } else { None };
                Event::EndFile { reason, error }
            }
            ffi::MPV_EVENT_FILE_LOADED => Event::FileLoaded,
            ffi::MPV_EVENT_IDLE => Event::Idle,
            ffi::MPV_EVENT_VIDEO_RECONFIG => Event::VideoReconfig,
            ffi::MPV_EVENT_AUDIO_RECONFIG => Event::AudioReconfig,
            ffi::MPV_EVENT_SEEK => Event::Seek,
            ffi::MPV_EVENT_PLAYBACK_RESTART => Event::PlaybackRestart,
            ffi::MPV_EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                let property = &*event.data.cast::<ffi::mpv_event_property>();
                let value = match property.format {
                    ffi::MPV_FORMAT_NONE => Node::None,
                    ffi::MPV_FORMAT_FLAG => Node::Flag(*property.data.cast::<c_int>() != 0),
                    ffi::MPV_FORMAT_INT64 => Node::Int64(*property.data.cast::<i64>()),
                    ffi::MPV_FORMAT_DOUBLE => Node::Double(*property.data.cast::<f64>()),
                    ffi::MPV_FORMAT_STRING => Node::String(lossy_string(*property.data.cast::<*const c_char>())),
                    ffi::MPV_FORMAT_NODE => Node::from_raw(&*property.data.cast::<ffi::mpv_node>()),
                    _ => Node::None,
                };
                Event::PropertyChange { id: event.reply_userdata, name: lossy_string(property.name), value }
            }
            ffi::MPV_EVENT_QUEUE_OVERFLOW => Event::QueueOverflow,
            other => Event::Other(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A core that is not initialised yet, or `None` when libmpv is not
    /// installed on this machine.
    fn created() -> Option<Mpv> {
        match Mpv::create() {
            Ok(mpv) => Some(mpv),
            // A libmpv named by IRYS_LIBMPV must load; otherwise skip when none is installed.
            Err(MpvError::Load(error)) if std::env::var_os("IRYS_LIBMPV").is_none() => {
                eprintln!("skipping: {error}");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    /// A headless core, or `None` when libmpv is not installed on this machine.
    fn headless() -> Option<Mpv> {
        let mpv = created()?;
        for (name, value) in [("vo", "null"), ("ao", "null"), ("idle", "yes"), ("config", "no"), ("terminal", "no")] {
            mpv.set_option(name, value).unwrap();
        }
        mpv.initialize().unwrap();
        Some(mpv)
    }

    fn wait_for(mpv: &Mpv, mut matches: impl FnMut(&Event) -> bool) -> Option<Event> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let event = mpv.wait_event(0.5);
            if matches(&event) {
                return Some(event);
            }
        }
        None
    }

    #[test]
    fn engine_initialises_and_shuts_down() {
        let Some(mpv) = headless() else { return };
        assert!(mpv.get_string("mpv-version").unwrap().starts_with("mpv"));
        drop(mpv);
    }

    #[test]
    fn loads_generated_media_and_reports_properties() {
        let Some(mpv) = headless() else { return };
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("tone.wav");
        crate::test_support::write_wav(&wav, 2.0, 440.0);
        mpv.observe_property(7, "duration", Format::Double).unwrap();
        let load = Node::map([
            ("name", Node::from("loadfile")),
            ("url", Node::from(wav.to_str().unwrap())),
            ("flags", Node::from("replace")),
        ]);
        mpv.command_node_async(1, &load).unwrap();
        assert!(wait_for(&mpv, |event| *event == Event::FileLoaded).is_some(), "file never loaded");
        let duration =
            wait_for(&mpv, |event| matches!(event, Event::PropertyChange { id: 7, value: Node::Double(_), .. }));
        match duration {
            Some(Event::PropertyChange { value: Node::Double(seconds), .. }) => {
                assert!((seconds - 2.0).abs() < 0.1, "duration was {seconds}")
            }
            other => panic!("no duration event: {other:?}"),
        }
        mpv.set_property_async("pause", true).unwrap();
        mpv.command_async(2, &["seek", "1", "absolute"]).unwrap();
        assert!(wait_for(&mpv, |event| matches!(event, Event::CommandReply { userdata: 2, error: None })).is_some());
    }

    #[test]
    fn reports_errors_for_missing_files() {
        let Some(mpv) = headless() else { return };
        mpv.command_async(1, &["loadfile", "/definitely/not/here.mkv"]).unwrap();
        let end = wait_for(&mpv, |event| matches!(event, Event::EndFile { .. }));
        assert!(matches!(end, Some(Event::EndFile { reason: EndReason::Error, error: Some(_) })), "{end:?}");
    }

    #[test]
    fn reports_unknown_properties() {
        let Some(mpv) = headless() else { return };
        assert!(mpv.set_property_async("definitely-not-an-option", true).is_ok());
        assert!(mpv.get_node("definitely-not-a-property").is_err());
    }

    #[test]
    fn tells_unknown_options_from_invalid_values() {
        let Some(mpv) = created() else { return };
        assert!(mpv.set_option("definitely-not-an-option", "no").unwrap_err().is_unknown_option());
        assert!(!mpv.set_option("idle", "sometimes").unwrap_err().is_unknown_option());
        assert!(mpv.set_option("idle", "yes").is_ok());
    }
}
