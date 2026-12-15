//! The system's media controls: what they show and what they ask for.

use slint::ComponentHandle;

use super::view::choose_title;
use super::{App, with_app};
use crate::media_controls::{Command, Loop, MediaControls, Snapshot, Status};
use crate::playlist::Repeat;

/// The file the media controls describe, fixed when the player starts it so
/// that the details of one file never mix with the next one's.
#[derive(Debug, Default)]
pub(super) struct NowPlaying {
    /// Counts the files started, so clients can tell them apart.
    track: u64,
    url: String,
    /// The playlist entry's name, for files without a title of their own.
    name: String,
}

impl App {
    /// Start publishing to the system's media controls. Call once the
    /// window is shown: Windows ties its controls to the window.
    pub(super) fn start_media_controls(&mut self) {
        let handle = |command| {
            let _ = slint::invoke_from_event_loop(move || with_app(move |app| app.media_command(command)));
        };
        self.media_controls = MediaControls::start(handle, self.window.window());
        self.publish_media();
    }

    /// Remember the file the player has just started.
    pub(super) fn note_file_started(&mut self) {
        let item = self.playlist.current_item();
        self.now_playing = NowPlaying {
            track: self.now_playing.track + 1,
            url: item.map(|item| item.source.uri()).unwrap_or_default(),
            name: item.map(|item| item.title.clone()).unwrap_or_default(),
        };
    }

    /// Tell the media controls what is playing. Only changes go out.
    pub(super) fn publish_media(&mut self) {
        if self.media_controls.is_none() {
            return;
        }
        let snapshot = self.media_snapshot();
        let position = self.state.position;
        if let Some(controls) = &mut self.media_controls {
            controls.update(&snapshot, position);
        }
    }

    fn media_snapshot(&self) -> Snapshot {
        let state = &self.state;
        let status = if !state.has_media() {
            Status::Stopped
        } else if state.paused || state.ended {
            Status::Paused
        } else {
            Status::Playing
        };
        let (can_previous, can_next) = self.navigation();
        Snapshot {
            status,
            track: self.now_playing.track,
            title: choose_title(&self.now_playing.name, &state.title, state.path.as_deref()),
            url: self.now_playing.url.clone(),
            duration: state.duration,
            can_play: state.has_media() || !self.playlist.is_empty(),
            can_next,
            can_previous,
            can_seek: state.seekable,
            volume: state.volume / 100.0,
            rate: state.speed,
            loop_status: match self.playlist.repeat() {
                Repeat::Off => Loop::None,
                Repeat::One => Loop::Track,
                Repeat::All => Loop::Playlist,
            },
            shuffle: self.playlist.shuffle(),
        }
    }

    fn media_command(&mut self, command: Command) {
        match command {
            Command::Play => {
                if !self.state.has_media() || self.state.paused || self.state.ended {
                    self.toggle_pause();
                }
            }
            Command::Pause => {
                if self.state.has_media() && !self.state.paused {
                    self.engine.set_paused(true);
                }
            }
            Command::PlayPause => self.toggle_pause(),
            Command::Stop => {
                if self.state.has_media() {
                    self.stop();
                }
            }
            Command::Next => self.next(),
            Command::Previous => self.previous(),
            Command::SeekBy(seconds) => self.seek_relative(seconds),
            Command::SeekTo(seconds) => {
                let end = self.state.duration.map_or(seconds, |duration| duration.min(seconds));
                self.request_seek(end.max(0.0), true);
            }
            Command::SetVolume(volume) => self.set_volume(volume * 100.0, true),
            #[cfg(target_os = "linux")]
            Command::SetRate(rate) => self.set_speed(rate),
            #[cfg(target_os = "linux")]
            Command::SetLoop(mode) => self.set_repeat(match mode {
                Loop::None => Repeat::Off,
                Loop::Track => Repeat::One,
                Loop::Playlist => Repeat::All,
            }),
            Command::SetShuffle(shuffle) => {
                if shuffle != self.playlist.shuffle() {
                    self.toggle_shuffle();
                }
            }
            Command::Open(uri) => self.open_arguments(vec![uri], false),
            Command::Raise => self.raise_window(),
            Command::Quit => self.close_window(),
        }
    }
}
