//! The Windows System Media Transport Controls, through souvlaki. Media
//! keys and the volume flyout use them. Calls are made on the UI thread,
//! which owns the window they belong to.

use std::sync::Arc;
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use souvlaki::{MediaControlEvent, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

use super::{Command, Snapshot, Status};

type Handler = Arc<dyn Fn(Command) + Send + Sync>;

/// Windows shows the timeline without advancing it, so progress is sent
/// again this often while playing.
const TIMELINE_INTERVAL: Duration = Duration::from_secs(5);
/// How far the fast-forward and rewind buttons move.
const SEEK_STEP: f64 = 10.0;

pub(super) struct Backend {
    controls: souvlaki::MediaControls,
    status: Status,
    sent_at: Option<Instant>,
}

impl Backend {
    pub(super) fn start(handle: Handler, window: &slint::Window) -> Option<Backend> {
        let hwnd = match window.window_handle().window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get() as *mut std::ffi::c_void,
            _ => return None,
        };
        let config = PlatformConfig { display_name: crate::APP_NAME, dbus_name: "irys", hwnd: Some(hwnd) };
        let mut controls = match souvlaki::MediaControls::new(config) {
            Ok(controls) => controls,
            Err(error) => {
                tracing::warn!(%error, "could not start the media controls");
                return None;
            }
        };
        let attached = controls.attach(move |event| {
            if let Some(command) = command(event) {
                handle(command);
            }
        });
        if let Err(error) = attached {
            tracing::warn!(%error, "could not start the media controls");
            return None;
        }
        Some(Backend { controls, status: Status::Stopped, sent_at: None })
    }

    pub(super) fn publish(&mut self, snapshot: &Snapshot, position: f64) {
        let metadata = MediaMetadata {
            title: Some(snapshot.title.as_str()),
            duration: snapshot.duration.and_then(|duration| Duration::try_from_secs_f64(duration).ok()),
            ..MediaMetadata::default()
        };
        if let Err(error) = self.controls.set_metadata(metadata) {
            tracing::debug!(%error, "could not update the media controls");
        }
        self.status = snapshot.status;
        self.send_playback(position);
    }

    pub(super) fn set_position(&mut self, position: f64, seeked: bool) {
        let due = self.sent_at.is_none_or(|sent| sent.elapsed() >= TIMELINE_INTERVAL);
        if seeked || (self.status == Status::Playing && due) {
            self.send_playback(position);
        }
    }

    fn send_playback(&mut self, position: f64) {
        let progress = Duration::try_from_secs_f64(position).ok().map(MediaPosition);
        let playback = match self.status {
            Status::Playing => MediaPlayback::Playing { progress },
            Status::Paused => MediaPlayback::Paused { progress },
            Status::Stopped => MediaPlayback::Stopped,
        };
        if let Err(error) = self.controls.set_playback(playback) {
            tracing::debug!(%error, "could not update the media controls");
        }
        self.sent_at = Some(Instant::now());
    }
}

fn command(event: MediaControlEvent) -> Option<Command> {
    let signed = |direction: SeekDirection, seconds: f64| match direction {
        SeekDirection::Forward => seconds,
        SeekDirection::Backward => -seconds,
    };
    Some(match event {
        MediaControlEvent::Play => Command::Play,
        MediaControlEvent::Pause => Command::Pause,
        MediaControlEvent::Toggle => Command::PlayPause,
        MediaControlEvent::Next => Command::Next,
        MediaControlEvent::Previous => Command::Previous,
        MediaControlEvent::Stop => Command::Stop,
        MediaControlEvent::Seek(direction) => Command::SeekBy(signed(direction, SEEK_STEP)),
        MediaControlEvent::SeekBy(direction, amount) => Command::SeekBy(signed(direction, amount.as_secs_f64())),
        MediaControlEvent::SetPosition(MediaPosition(position)) => Command::SeekTo(position.as_secs_f64()),
        MediaControlEvent::SetVolume(volume) => Command::SetVolume(volume.clamp(0.0, 1.0)),
        MediaControlEvent::SetShuffle(shuffle) => Command::SetShuffle(shuffle),
        MediaControlEvent::OpenUri(uri) => Command::Open(uri),
        MediaControlEvent::Raise => Command::Raise,
        MediaControlEvent::Quit => Command::Quit,
        _ => return None,
    })
}
