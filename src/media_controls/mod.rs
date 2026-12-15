//! The system's media controls: MPRIS on Linux, which media keys and panel
//! widgets talk to, and the System Media Transport Controls on Windows.
//! Elsewhere nothing is published.
//!
//! The application publishes a [`Snapshot`] whenever its state changes and
//! gets [`Command`]s back on another thread.

use std::time::Instant;

#[cfg(target_os = "linux")]
mod mpris;
#[cfg(windows)]
mod smtc;

#[cfg(target_os = "linux")]
use mpris::Backend;
#[cfg(windows)]
use smtc::Backend;

/// A request from the system: a media key, a panel widget or another app.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    /// Move by this many seconds.
    SeekBy(f64),
    /// Go to this many seconds into the media.
    SeekTo(f64),
    /// From 0.0 to 1.0.
    SetVolume(f64),
    /// Only MPRIS asks for a speed or loop mode.
    #[cfg(target_os = "linux")]
    SetRate(f64),
    #[cfg(target_os = "linux")]
    SetLoop(Loop),
    SetShuffle(bool),
    /// A path or URL, to be validated like any other input.
    Open(String),
    Raise,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Stopped,
    Paused,
    Playing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Loop {
    #[default]
    None,
    Track,
    Playlist,
}

/// What the system shows: the media and what can be done with it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub status: Status,
    /// Changes with every file opened, so clients never mix up two files.
    pub track: u64,
    pub title: String,
    /// A `file://` URI, or a URL without credentials or query.
    pub url: String,
    pub duration: Option<f64>,
    /// Play can start something: media is open or the playlist has items.
    pub can_play: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
    /// From 0.0 to 1.0.
    pub volume: f64,
    pub rate: f64,
    pub loop_status: Loop,
    pub shuffle: bool,
}

/// Publishes snapshots to the system and passes its commands on.
pub struct MediaControls {
    #[cfg(any(target_os = "linux", windows))]
    backend: Backend,
    last: Option<Snapshot>,
    progress: Option<Progress>,
}

/// Where playback was at a moment, to tell seeks from normal progress.
#[derive(Debug, Clone, Copy)]
struct Progress {
    position: f64,
    at: Instant,
    playing: bool,
    rate: f64,
}

/// A position this far from where playback should be counts as a seek.
const JUMP: f64 = 1.0;

impl Progress {
    fn jumped_to(&self, position: f64, now: Instant) -> bool {
        let elapsed = if self.playing { now.duration_since(self.at).as_secs_f64() * self.rate } else { 0.0 };
        (position - (self.position + elapsed)).abs() > JUMP
    }
}

impl MediaControls {
    /// Start publishing, or `None` where there are no media controls.
    /// `handle` gets commands on another thread.
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(unused_variables))]
    pub fn start(handle: impl Fn(Command) + Send + Sync + 'static, window: &slint::Window) -> Option<MediaControls> {
        #[cfg(any(target_os = "linux", windows))]
        {
            let backend = Backend::start(std::sync::Arc::new(handle), window)?;
            Some(MediaControls { backend, last: None, progress: None })
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            None
        }
    }

    /// Publish the state and position. Cheap to call often: only changes
    /// go out, and a jump in position is reported as a seek.
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(unused_variables))]
    pub fn update(&mut self, snapshot: &Snapshot, position: f64) {
        let now = Instant::now();
        let same_track = self.last.as_ref().is_some_and(|last| last.track == snapshot.track);
        let seeked = same_track && self.progress.is_some_and(|progress| progress.jumped_to(position, now));
        #[cfg(any(target_os = "linux", windows))]
        {
            if self.last.as_ref() != Some(snapshot) {
                self.backend.publish(snapshot, position);
            }
            self.backend.set_position(position, seeked);
        }
        if self.last.as_ref() != Some(snapshot) {
            self.last = Some(snapshot.clone());
        }
        let playing = snapshot.status == Status::Playing;
        self.progress = Some(Progress { position, at: now, playing, rate: snapshot.rate });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn tells_seeks_from_progress() {
        let start = Instant::now();
        let playing = Progress { position: 10.0, at: start, playing: true, rate: 1.0 };
        assert!(!playing.jumped_to(12.0, start + Duration::from_secs(2)));
        assert!(!playing.jumped_to(10.5, start + Duration::from_millis(250)));
        assert!(playing.jumped_to(40.0, start + Duration::from_secs(2)));
        assert!(playing.jumped_to(0.0, start + Duration::from_millis(100)));

        let fast = Progress { rate: 2.0, ..playing };
        assert!(!fast.jumped_to(14.0, start + Duration::from_secs(2)));

        let paused = Progress { playing: false, ..playing };
        assert!(!paused.jumped_to(10.0, start + Duration::from_secs(30)));
        assert!(paused.jumped_to(20.0, start + Duration::from_secs(1)));
    }
}
