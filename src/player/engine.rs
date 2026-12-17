//! The playback engine: one libmpv core configured for embedding, an event
//! thread that turns libmpv events into batches of [`PlayerEvent`]s, and the
//! asynchronous commands the UI thread may issue while it renders video.
//!
//! # Event delivery
//!
//! The event thread blocks in `mpv_wait_event`, drains every queued event,
//! and hands each batch to the sink (normally a closure that posts to the
//! Slint event loop). High-frequency properties such as `time-pos` are
//! coalesced: only their newest value is sent, at most every
//! [`HIGH_FREQUENCY_INTERVAL`], so playback never floods the UI thread.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::events::{Observed, PlayerEvent, Request};
use super::media::redact_urls;
use super::mpv::{Event, LogLevel, Mpv, MpvError, Value};
use super::node::Node;
use super::{MAX_SPEED, MIN_SPEED};

/// Minimum time between two deliveries of a high-frequency property.
pub const HIGH_FREQUENCY_INTERVAL: Duration = Duration::from_millis(100);

/// Options every Irys core uses. Applied after the caller's options, so the
/// embedding and safety settings cannot be overridden.
const BASE_OPTIONS: &[(&str, &str)] = &[
    // Embedding: video goes through the render API, the UI owns input/OSD.
    ("vo", "libmpv"),
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-cursor", "no"),
    ("terminal", "no"),
    // Never read user mpv configuration.
    ("config", "no"),
    ("audio-client-name", "Irys Player"),
    // Per-file adjustments that should not leak into the next file.
    (
        "reset-on-next-file",
        "video-zoom,video-pan-x,video-pan-y,video-rotate,video-aspect-override,audio-delay,sub-delay",
    ),
];

/// Options that keep scripts and the helpers they run (youtube-dl, the
/// on-screen controller, the console) from loading. libmpv has each one only
/// when it is built with what the option turns off: the built-in scripts
/// need Lua, and `load-scripts` needs Lua, JavaScript or C plugins. Newer
/// versions add more. A missing option has nothing to stop, so that is the
/// only failure allowed.
const SCRIPT_OPTIONS: &[(&str, &str)] = &[
    ("load-scripts", "no"),
    ("osc", "no"),
    ("ytdl", "no"),
    ("load-stats-overlay", "no"),
    ("load-osd-console", "no"),
    ("load-auto-profiles", "no"),
    ("load-console", "no"),
    ("load-select", "no"),
    ("load-commands", "no"),
    ("load-context-menu", "no"),
    ("load-positioning", "no"),
];

/// Options renamed in newer libmpv versions, as (current name, old name).
/// The engine uses whichever this libmpv accepts.
const RENAMED_OPTIONS: &[(&str, &str)] =
    &[("sub-outline-size", "sub-border-size"), ("sub-outline-color", "sub-border-color")];

pub type Sink = Box<dyn Fn(Vec<PlayerEvent>) + Send + 'static>;

pub struct Engine {
    mpv: Arc<Mpv>,
    event_thread: Option<JoinHandle<()>>,
    /// Current option names that this libmpv only knows by an older name.
    renamed: HashMap<&'static str, &'static str>,
}

impl Engine {
    /// Create and start a core. `options` come from the user's settings and
    /// are applied before the base options.
    pub fn new(options: &[(String, String)], sink: Sink) -> Result<Engine, MpvError> {
        let mpv = Mpv::create()?;
        let mut renamed = HashMap::new();
        for (name, value) in options {
            let Err(error) = mpv.set_option(name, value) else { continue };
            let old_name = RENAMED_OPTIONS.iter().find(|(current, _)| current == name);
            match old_name {
                Some(&(current, old)) if mpv.set_option(old, value).is_ok() => {
                    renamed.insert(current, old);
                }
                // Options differ between libmpv versions; not fatal.
                _ => tracing::info!(%error, "ignoring an option this libmpv does not accept"),
            }
        }
        for (name, value) in BASE_OPTIONS {
            mpv.set_option(name, value)?;
        }
        for (name, value) in SCRIPT_OPTIONS {
            match mpv.set_option(name, value) {
                Ok(()) => {}
                Err(error) if error.is_unknown_option() => {
                    tracing::debug!(option = name, "not in this libmpv, so there is nothing to turn off");
                }
                Err(error) => return Err(error),
            }
        }
        mpv.initialize()?;
        let log_level = std::env::var("IRYS_MPV_LOG").unwrap_or_else(|_| "warn".to_owned());
        mpv.request_log_messages(&log_level)?;
        for observed in Observed::ALL {
            let (name, format) = observed.property();
            mpv.observe_property(observed.id(), name, format)?;
        }

        let mpv = Arc::new(mpv);
        let thread_mpv = mpv.clone();
        let event_thread = std::thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || event_loop(&thread_mpv, &sink))
            .map_err(|error| MpvError::Api {
                context: "starting the event thread".into(),
                code: 0,
                message: error.to_string(),
            })?;
        Ok(Engine { mpv, event_thread: Some(event_thread), renamed })
    }

    /// The core, for creating the video renderer and for blocking queries
    /// from helper threads.
    pub fn mpv(&self) -> &Arc<Mpv> {
        &self.mpv
    }

    fn run(&self, request: Request, args: &[&str]) {
        if let Err(error) = self.mpv.command_async(request as u64, args) {
            tracing::warn!(%error, "command failed");
        }
    }

    fn set(&self, name: &str, value: impl Into<Value>) {
        let name = self.renamed.get(name).copied().unwrap_or(name);
        if let Err(error) = self.mpv.set_property_async(name, value) {
            tracing::warn!(%error, "setting a property failed");
        }
    }

    /// Load a file or URL, replacing the current one, optionally starting at
    /// `start` seconds.
    pub fn load(&self, target: &str, start: Option<f64>) {
        let mut entries =
            vec![("name", Node::from("loadfile")), ("url", Node::from(target)), ("flags", "replace".into())];
        if let Some(start) = start.filter(|start| start.is_finite() && *start > 0.0) {
            // A plain number never needs escaping in an option list.
            entries.push(("options", Node::from(format!("start={start:.3}"))));
        }
        if let Err(error) = self.mpv.command_node_async(Request::Load as u64, &Node::map(entries)) {
            tracing::warn!(%error, "loading failed");
        }
    }

    pub fn stop(&self) {
        self.run(Request::Other, &["stop"]);
    }

    pub fn set_paused(&self, paused: bool) {
        self.set("pause", paused);
    }

    /// Seek to an absolute position. `exact` seeks are precise but slower;
    /// use keyframe seeks while the user drags the timeline.
    pub fn seek_to(&self, seconds: f64, exact: bool) {
        let target = format!("{:.3}", seconds.max(0.0));
        self.run(Request::Seek, &["seek", &target, if exact { "absolute+exact" } else { "absolute+keyframes" }]);
    }

    pub fn set_volume(&self, volume: f64) {
        self.set("volume", volume.clamp(0.0, 100.0));
    }

    pub fn set_muted(&self, muted: bool) {
        self.set("mute", muted);
    }

    pub fn set_speed(&self, speed: f64) {
        self.set("speed", speed.clamp(MIN_SPEED, MAX_SPEED));
    }

    /// Select an audio track by id, or disable audio with `None`.
    pub fn set_audio_track(&self, id: Option<i64>) {
        match id {
            Some(id) => self.set("aid", id),
            None => self.set("aid", "no"),
        }
    }

    /// Select a subtitle track by id, or hide subtitles with `None`.
    pub fn set_subtitle_track(&self, id: Option<i64>) {
        match id {
            Some(id) => self.set("sid", id),
            None => self.set("sid", "no"),
        }
    }

    /// Add an external subtitle file and select it.
    pub fn add_subtitle(&self, path: &str) {
        self.run(Request::AddSubtitle, &["sub-add", path, "select"]);
    }

    pub fn frame_step(&self, forward: bool) {
        self.run(Request::Other, &[if forward { "frame-step" } else { "frame-back-step" }]);
    }

    /// Save a screenshot of the video with subtitles to the configured folder.
    pub fn screenshot(&self) {
        self.run(Request::Screenshot, &["screenshot", "subtitles"]);
    }

    pub fn set_chapter(&self, index: usize) {
        self.set("chapter", index as i64);
    }

    pub fn set_loop_file(&self, enabled: bool) {
        self.set("loop-file", if enabled { "inf" } else { "no" });
    }

    /// Set any property. For settings that have no dedicated method.
    pub fn set_property(&self, name: &str, value: impl Into<Value>) {
        self.set(name, value);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // `quit` makes libmpv send MPV_EVENT_SHUTDOWN, which ends the event
        // thread and releases its reference to the core.
        let _ = self.mpv.command_async(0, &["quit"]);
        if let Some(thread) = self.event_thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the mpv event thread panicked");
        }
    }
}

enum Step {
    /// The queue is empty or the wait timed out.
    Empty,
    Event(PlayerEvent),
    HighFrequency(Observed, Node),
    Shutdown,
    Ignored,
}

fn translate(event: Event) -> Step {
    match event {
        Event::None => Step::Empty,
        Event::Shutdown => Step::Shutdown,
        Event::Log { prefix, level, text } => {
            let text = redact_urls(&text);
            match level {
                LogLevel::Fatal | LogLevel::Error => tracing::error!(target: "mpv", "{prefix}: {text}"),
                LogLevel::Warn => tracing::warn!(target: "mpv", "{prefix}: {text}"),
                LogLevel::Info => tracing::info!(target: "mpv", "{prefix}: {text}"),
                LogLevel::Verbose => tracing::debug!(target: "mpv", "{prefix}: {text}"),
            }
            Step::Ignored
        }
        Event::PropertyChange { id, value, .. } => match Observed::from_id(id) {
            Some(observed) if observed.is_high_frequency() => Step::HighFrequency(observed, value),
            Some(observed) => Step::Event(PlayerEvent::Property(observed, value)),
            None => Step::Ignored,
        },
        Event::CommandReply { userdata, error } => {
            Step::Event(PlayerEvent::CommandReply { request: Request::from_id(userdata), error })
        }
        Event::StartFile => Step::Event(PlayerEvent::FileStarted),
        Event::FileLoaded => Step::Event(PlayerEvent::FileLoaded),
        Event::EndFile { reason, error } => Step::Event(PlayerEvent::FileEnded { reason, error }),
        Event::PlaybackRestart => Step::Event(PlayerEvent::Restarted),
        Event::QueueOverflow => {
            tracing::warn!("libmpv event queue overflowed");
            Step::Ignored
        }
        Event::Idle | Event::Seek | Event::VideoReconfig | Event::AudioReconfig | Event::Other(_) => Step::Ignored,
    }
}

fn event_loop(mpv: &Mpv, sink: &Sink) {
    let mut batch = Vec::new();
    let mut latest: HashMap<Observed, Node> = HashMap::new();
    let mut last_flush = Instant::now() - HIGH_FREQUENCY_INTERVAL;
    loop {
        let timeout = if latest.is_empty() {
            -1.0
        } else {
            HIGH_FREQUENCY_INTERVAL.saturating_sub(last_flush.elapsed()).as_secs_f64()
        };
        let mut event = mpv.wait_event(timeout);
        let mut shutdown = false;
        loop {
            match translate(event) {
                Step::Empty => break,
                Step::Event(event) => batch.push(event),
                Step::HighFrequency(observed, value) => {
                    latest.insert(observed, value);
                }
                Step::Shutdown => {
                    shutdown = true;
                    break;
                }
                Step::Ignored => {}
            }
            event = mpv.wait_event(0.0);
        }
        // Send coalesced values when they are due, and always together with
        // other events so a batch is a consistent snapshot (for example a
        // seek and the new position).
        if !latest.is_empty() && (last_flush.elapsed() >= HIGH_FREQUENCY_INTERVAL || !batch.is_empty() || shutdown) {
            batch.extend(latest.drain().map(|(observed, value)| PlayerEvent::Property(observed, value)));
            last_flush = Instant::now();
        }
        if shutdown {
            batch.push(PlayerEvent::Shutdown);
        }
        if !batch.is_empty() {
            sink(std::mem::take(&mut batch));
        }
        if shutdown {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn engine() -> Option<(Engine, mpsc::Receiver<Vec<PlayerEvent>>)> {
        let (sender, receiver) = mpsc::channel();
        let options = [("vo", "null"), ("ao", "null")].map(|(name, value)| (name.to_owned(), value.to_owned()));
        match Engine::new(&options, Box::new(move |batch| drop(sender.send(batch)))) {
            Ok(engine) => Some((engine, receiver)),
            // A libmpv named by IRYS_LIBMPV must load; otherwise skip when none is installed.
            Err(MpvError::Load(error)) if std::env::var_os("IRYS_LIBMPV").is_none() => {
                eprintln!("skipping: {error}");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    /// Every event received so far, for assertions that do not depend on
    /// how libmpv happens to split events into batches.
    struct Recorder {
        receiver: mpsc::Receiver<Vec<PlayerEvent>>,
        seen: Vec<PlayerEvent>,
    }

    impl Recorder {
        /// Wait (up to ten seconds) until an event matching `wanted` has been
        /// received after event number `from`.
        fn wait_for(&mut self, from: usize, wanted: impl Fn(&PlayerEvent) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if self.seen.iter().skip(from).any(&wanted) {
                    return;
                }
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else { break };
                match self.receiver.recv_timeout(remaining) {
                    Ok(batch) => self.seen.extend(batch),
                    Err(_) => break,
                }
            }
            panic!("condition not met; events: {:?}", self.seen);
        }
    }

    #[test]
    fn plays_seeks_and_reaches_the_end() {
        let Some((engine, receiver)) = engine() else { return };
        let mut recorder = Recorder { receiver, seen: Vec::new() };
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("tone.wav");
        crate::test_support::write_wav(&wav, 1.5, 440.0);

        engine.load(wav.to_str().unwrap(), Some(0.5));
        recorder.wait_for(0, |event| *event == PlayerEvent::FileStarted);
        recorder.wait_for(0, |event| *event == PlayerEvent::FileLoaded);
        recorder.wait_for(0, |event| matches!(event, PlayerEvent::Property(Observed::Duration, Node::Double(_))));
        // The start option applies: the first position is near 0.5 s, not 0.
        recorder.wait_for(0, |event| matches!(event, PlayerEvent::Property(Observed::TimePos, Node::Double(_))));
        let first_position = recorder.seen.iter().find_map(|event| match event {
            PlayerEvent::Property(Observed::TimePos, Node::Double(position)) => Some(*position),
            _ => None,
        });
        assert!(first_position.is_some_and(|position| position >= 0.45), "started at {first_position:?}");

        engine.set_paused(true);
        let mark = recorder.seen.len();
        engine.seek_to(1.0, true);
        recorder
            .wait_for(mark, |event| matches!(event, PlayerEvent::CommandReply { request: Request::Seek, error: None }));
        engine.set_paused(false);
        recorder.wait_for(mark, |event| matches!(event, PlayerEvent::Property(Observed::EofReached, Node::Flag(true))));
        drop(engine);
    }

    #[test]
    fn reports_load_errors() {
        let Some((engine, receiver)) = engine() else { return };
        let mut recorder = Recorder { receiver, seen: Vec::new() };
        engine.load("/nonexistent/irys-test.mkv", None);
        recorder.wait_for(0, |event| {
            matches!(event, PlayerEvent::FileEnded { reason: crate::player::mpv::EndReason::Error, error: Some(_) })
        });
    }

    #[test]
    fn shuts_down_cleanly() {
        let Some((engine, receiver)) = engine() else { return };
        drop(engine);
        let all: Vec<PlayerEvent> = receiver.try_iter().flatten().collect();
        assert_eq!(all.last(), Some(&PlayerEvent::Shutdown));
    }
}
