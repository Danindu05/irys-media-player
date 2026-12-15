//! What the user can ask for: playback commands, keyboard shortcuts, mouse
//! gestures and the short on-screen messages that confirm them.

use std::time::{Duration, Instant};

use slint::{ComponentHandle, Image, TimerMode};

use super::seeking::Seek;
use super::{App, with_app};
use crate::player::tracks::TrackKind;
use crate::player::{MAX_SPEED, MIN_SPEED};
use crate::playlist::Repeat;
use crate::ui::shortcuts::{Action, KeyCombo};
use crate::utils::time::format_time;
use crate::{Icons, Playback, Shell};

/// How long a single click waits before toggling pause, so that a double
/// click can claim it instead.
const CLICK_DELAY: Duration = Duration::from_millis(220);
/// A double click within this time of a single-click pause undoes it.
const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(600);
const SPEED_STEPS: [f64; 10] = [MIN_SPEED, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, MAX_SPEED];
/// Scroll distance, in logical pixels, for one volume step.
const WHEEL_STEP: f32 = 40.0;

impl App {
    pub(super) fn icons(&self) -> Icons<'_> {
        self.window.global::<Icons>()
    }

    /// Show a short message over the video.
    pub(super) fn osd(&mut self, icon: Option<Image>, text: impl Into<slint::SharedString>) {
        let shell = self.window.global::<Shell>();
        self.osd_serial = self.osd_serial.wrapping_add(1);
        shell.set_osd_icon(icon.unwrap_or_default());
        shell.set_osd_text(text.into());
        shell.set_osd_serial(self.osd_serial);
    }

    pub(super) fn toggle_pause(&mut self) {
        if !self.state.has_media() {
            let index = self.playlist.current().or_else(|| (!self.playlist.is_empty()).then_some(0));
            if let Some(index) = index {
                self.play_index(index);
            }
            return;
        }
        if self.state.ended {
            self.engine.seek_to(0.0, true);
            self.engine.set_paused(false);
            return;
        }
        self.engine.set_paused(!self.state.paused);
    }

    pub(super) fn stop(&mut self) {
        self.go_back();
    }

    /// A seek from the timeline. While the user drags, keyframe seeks keep
    /// up with the pointer; the final seek on release is exact.
    pub(super) fn seek_from_ui(&mut self, seconds: f64, final_seek: bool) {
        self.request_seek(seconds, final_seek);
        if final_seek {
            self.state.position = seconds;
        }
    }

    /// Send a seek, or keep it as the next one if a seek is still running.
    /// Only the newest waiting seek is kept.
    pub(super) fn request_seek(&mut self, seconds: f64, exact: bool) {
        if !self.state.seekable {
            return;
        }
        if let Some(seek) = self.seeks.request(Seek { seconds, exact }, Instant::now()) {
            self.engine.seek_to(seek.seconds, seek.exact);
        }
    }

    pub(super) fn on_seek_finished(&mut self) {
        if let Some(seek) = self.seeks.finished(Instant::now()) {
            self.engine.seek_to(seek.seconds, seek.exact);
        }
    }

    pub(super) fn seek_relative(&mut self, delta: f64) {
        if !self.state.seekable {
            return;
        }
        // Each jump goes on from where the last one is going, so quick
        // presses add up even before libmpv has caught up with them.
        let from = self.seeks.target().unwrap_or(self.state.position);
        let target = from + delta;
        let target = match self.state.duration {
            Some(duration) => target.clamp(0.0, (duration - 0.5).max(0.0)),
            None => target.max(0.0),
        };
        self.request_seek(target, true);
        let icon = if delta < 0.0 { self.icons().get_skip_back_10() } else { self.icons().get_skip_forward_10() };
        let total = self.state.duration.map(|duration| format!(" / {}", format_time(duration))).unwrap_or_default();
        self.osd(Some(icon), format!("{}{total}", format_time(target)));
    }

    pub(super) fn set_volume(&mut self, volume: f64, announce: bool) {
        let volume = volume.clamp(0.0, 100.0).round();
        self.engine.set_volume(volume);
        if self.state.muted && volume > 0.0 {
            self.engine.set_muted(false);
        }
        self.state.volume = volume;
        if announce {
            let icon = self.volume_icon(volume, false);
            self.osd(Some(icon), format!("Volume {volume:.0}%"));
        }
    }

    pub(super) fn adjust_volume(&mut self, delta: f64) {
        let base = if self.state.muted { 0.0 } else { self.state.volume };
        self.set_volume(base + delta, true);
    }

    pub(super) fn toggle_mute(&mut self) {
        let muted = !self.state.muted;
        self.engine.set_muted(muted);
        let icon = self.volume_icon(self.state.volume, muted);
        self.osd(Some(icon), if muted { "Muted".to_owned() } else { format!("Volume {:.0}%", self.state.volume) });
    }

    fn volume_icon(&self, volume: f64, muted: bool) -> Image {
        let icons = self.icons();
        if muted || volume <= 0.0 {
            icons.get_speaker_mute()
        } else if volume < 50.0 {
            icons.get_speaker_1()
        } else {
            icons.get_speaker_2()
        }
    }

    pub(super) fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(MIN_SPEED, MAX_SPEED);
        self.engine.set_speed(speed);
        let icon = self.icons().get_top_speed();
        self.osd(
            Some(icon),
            if (speed - 1.0).abs() < 0.001 { "Normal speed".to_owned() } else { format!("Speed {speed}×") },
        );
    }

    fn step_speed(&mut self, faster: bool) {
        let current = self.state.speed;
        let next = if faster {
            SPEED_STEPS.iter().copied().find(|step| *step > current + 0.001).unwrap_or(MAX_SPEED)
        } else {
            SPEED_STEPS.iter().rev().copied().find(|step| *step < current - 0.001).unwrap_or(MIN_SPEED)
        };
        self.set_speed(next);
    }

    pub(super) fn select_audio(&mut self, id: i64) {
        self.engine.set_audio_track(Some(id));
        let label = self.state.tracks_of(TrackKind::Audio).find(|track| track.id == id).map(|track| track.label());
        if let Some(label) = label {
            let icon = self.icons().get_headphones();
            self.osd(Some(icon), format!("Audio: {label}"));
        }
    }

    pub(super) fn select_subtitle(&mut self, id: Option<i64>) {
        self.engine.set_subtitle_track(id);
        if id.is_some() {
            self.engine.set_property("sub-visibility", true);
        }
        let label = id
            .and_then(|id| self.state.tracks_of(TrackKind::Subtitle).find(|track| track.id == id))
            .map_or_else(|| "Off".to_owned(), |track| track.label());
        let icon = if id.is_some() { self.icons().get_closed_caption() } else { self.icons().get_closed_caption_off() };
        self.osd(Some(icon), format!("Subtitles: {label}"));
    }

    fn cycle_subtitles(&mut self) {
        let ids: Vec<i64> = self.state.tracks_of(TrackKind::Subtitle).map(|track| track.id).collect();
        if ids.is_empty() {
            let icon = self.icons().get_closed_caption_off();
            self.osd(Some(icon), "No subtitles");
            return;
        }
        let current = self
            .state
            .selected(TrackKind::Subtitle)
            .filter(|_| self.state.subtitles_visible)
            .and_then(|track| ids.iter().position(|id| *id == track.id));
        // Off → first → … → last → off.
        let next = match current {
            None => Some(ids[0]),
            Some(index) => ids.get(index + 1).copied(),
        };
        self.select_subtitle(next);
    }

    fn cycle_audio(&mut self) {
        let ids: Vec<i64> = self.state.tracks_of(TrackKind::Audio).map(|track| track.id).collect();
        if ids.len() < 2 {
            let icon = self.icons().get_headphones();
            self.osd(Some(icon), if ids.is_empty() { "No audio" } else { "Only one audio track" });
            return;
        }
        let current = self.state.selected(TrackKind::Audio).and_then(|track| ids.iter().position(|id| *id == track.id));
        let next = ids[current.map_or(0, |index| (index + 1) % ids.len())];
        self.select_audio(next);
    }

    pub(super) fn adjust_sub_delay(&mut self, delta: f64) {
        let delay = ((self.state.sub_delay + delta) * 10.0).round() / 10.0;
        self.engine.set_property("sub-delay", delay);
        self.state.sub_delay = delay;
        let icon = self.icons().get_subtitles();
        self.osd(Some(icon), format!("Subtitle delay {delay:+.1} s"));
    }

    pub(super) fn adjust_audio_delay(&mut self, delta: f64) {
        let delay = ((self.state.audio_delay + delta) * 10.0).round() / 10.0;
        self.engine.set_property("audio-delay", delay);
        self.state.audio_delay = delay;
        let icon = self.icons().get_headphones();
        self.osd(Some(icon), format!("Audio delay {delay:+.1} s"));
    }

    pub(super) fn adjust_sub_scale(&mut self, delta: f64) {
        self.sub_scale = ((self.sub_scale + delta) * 10.0).round().clamp(3.0, 30.0) / 10.0;
        self.engine.set_property("sub-scale", self.sub_scale);
        self.window.global::<Playback>().set_sub_scale(self.sub_scale as f32);
        let icon = self.icons().get_subtitles();
        self.osd(Some(icon), format!("Subtitle size {:.0}%", self.sub_scale * 100.0));
    }

    pub(super) fn set_aspect(&mut self, label: &str) {
        let value = match label {
            "Auto" => "-1",
            "16:9" | "4:3" | "21:9" | "2.35:1" | "1:1" => label,
            _ => return,
        };
        self.engine.set_property("video-aspect-override", value);
        let icon = self.icons().get_aspect();
        self.osd(Some(icon), format!("Aspect ratio: {label}"));
    }

    pub(super) fn rotate(&mut self) {
        let rotation = (self.state.rotation + 90).rem_euclid(360);
        self.engine.set_property("video-rotate", rotation);
        let icon = self.icons().get_rotate();
        self.osd(Some(icon), format!("Rotation {rotation}°"));
    }

    pub(super) fn adjust_zoom(&mut self, delta: f64) {
        let zoom = ((self.state.zoom + delta) * 10.0).round().clamp(-20.0, 20.0) / 10.0;
        self.engine.set_property("video-zoom", zoom);
        let icon = if delta < 0.0 { self.icons().get_zoom_out() } else { self.icons().get_zoom_in() };
        self.osd(Some(icon), format!("Zoom {:.0}%", 2f64.powf(zoom) * 100.0));
    }

    pub(super) fn reset_video(&mut self) {
        self.engine.set_property("video-zoom", 0.0);
        self.engine.set_property("video-pan-x", 0.0);
        self.engine.set_property("video-pan-y", 0.0);
        self.engine.set_property("video-rotate", 0i64);
        self.engine.set_property("video-aspect-override", "-1");
        let icon = self.icons().get_reset();
        self.osd(Some(icon), "Video reset");
    }

    pub(super) fn frame_step(&mut self, forward: bool) {
        if self.state.has_media() {
            self.engine.frame_step(forward);
        }
    }

    pub(super) fn screenshot(&mut self) {
        if !self.state.has_media() || self.state.selected(TrackKind::Video).is_none() {
            return;
        }
        if let Some(paths) = &self.paths
            && let Err(error) = std::fs::create_dir_all(&paths.screenshot_dir)
        {
            tracing::warn!(%error, "could not create the screenshot folder");
        }
        self.engine.screenshot();
    }

    pub(super) fn select_chapter(&mut self, index: i32) {
        if let Ok(index) = usize::try_from(index)
            && index < self.state.chapters.len()
        {
            self.engine.set_chapter(index);
        }
    }

    pub(super) fn cycle_repeat(&mut self) {
        self.set_repeat(self.playlist.repeat().cycle());
    }

    pub(super) fn set_repeat(&mut self, repeat: Repeat) {
        self.playlist.set_repeat(repeat);
        self.engine.set_loop_file(repeat == Repeat::One);
        let (icon, text) = match repeat {
            Repeat::Off => (self.icons().get_repeat_off(), "Repeat off"),
            Repeat::All => (self.icons().get_repeat_all(), "Repeat all"),
            Repeat::One => (self.icons().get_repeat_one(), "Repeat this one"),
        };
        self.osd(Some(icon), text);
        self.push_playlist();
    }

    pub(super) fn toggle_shuffle(&mut self) {
        let shuffle = !self.playlist.shuffle();
        self.playlist.set_shuffle(shuffle);
        let icon = if shuffle { self.icons().get_shuffle() } else { self.icons().get_shuffle_off() };
        self.osd(Some(icon), if shuffle { "Shuffle on" } else { "Shuffle off" });
        self.push_playlist();
    }

    pub(super) fn dismiss_error(&mut self) {
        self.state.error = None;
        self.push_state(&Default::default());
    }

    // ---- Mouse ----------------------------------------------------------

    /// A click on the picture. With double-click full screen on, the pause
    /// waits briefly so a double click can be told apart.
    pub(super) fn video_clicked(&mut self) {
        if !self.config.interface.click_to_pause || !self.state.has_media() {
            return;
        }
        if !self.config.interface.double_click_fullscreen {
            self.toggle_pause();
            return;
        }
        if self.click_timer.running() {
            // The second click of a double click.
            self.click_timer.stop();
            return;
        }
        self.click_timer.start(TimerMode::SingleShot, CLICK_DELAY, || {
            with_app(|app| {
                app.toggle_pause();
                app.click_toggled_at = Some(Instant::now());
            });
        });
    }

    pub(super) fn video_double_clicked(&mut self) {
        if !self.config.interface.double_click_fullscreen {
            return;
        }
        self.click_timer.stop();
        // A slow double click may have paused already: undo that.
        if self.click_toggled_at.take().is_some_and(|at| at.elapsed() < DOUBLE_CLICK_WINDOW) {
            self.toggle_pause();
        }
        self.toggle_fullscreen();
    }

    pub(super) fn wheel(&mut self, delta: f32) {
        if !self.state.has_media() {
            return;
        }
        // Mouse wheels send large steps, touchpads many small ones.
        if self.wheel_accumulator.signum() != delta.signum() {
            self.wheel_accumulator = 0.0;
        }
        self.wheel_accumulator += delta;
        let steps = (self.wheel_accumulator / WHEEL_STEP).trunc();
        if steps == 0.0 && delta.abs() < WHEEL_STEP {
            return;
        }
        let steps = if steps == 0.0 { delta.signum() } else { steps };
        self.wheel_accumulator -= steps * WHEEL_STEP;
        if self.wheel_accumulator.abs() >= WHEEL_STEP {
            self.wheel_accumulator = 0.0;
        }
        self.adjust_volume(f64::from(steps) * 5.0);
    }

    // ---- Keyboard -------------------------------------------------------

    /// Handle a key the focused element did not use. Returns whether a
    /// shortcut ran.
    pub(super) fn key_pressed(
        &mut self,
        text: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
        meta: bool,
        repeat: bool,
    ) -> bool {
        if text == "\t" {
            // Keyboard navigation: keep the controls in view.
            self.show_controls();
            return false;
        }
        let Some(combo) = KeyCombo::from_event(text, ctrl, shift, alt, meta) else { return false };
        let Some(action) = self.keymap.action_for(&combo) else { return false };
        if repeat && !repeats(action) {
            return true;
        }
        self.perform(action);
        true
    }

    pub(super) fn perform(&mut self, action: Action) {
        let seek_short = self.config.playback.seek_short;
        let seek_long = self.config.playback.seek_long;
        match action {
            Action::PlayPause => self.toggle_pause(),
            Action::Stop => self.stop(),
            Action::SeekBackShort => self.seek_relative(-seek_short),
            Action::SeekForwardShort => self.seek_relative(seek_short),
            Action::SeekBackLong => self.seek_relative(-seek_long),
            Action::SeekForwardLong => self.seek_relative(seek_long),
            Action::SeekStart => self.request_seek(0.0, true),
            Action::SeekEnd => {
                if let Some(duration) = self.state.duration {
                    self.request_seek((duration - 1.0).max(0.0), true);
                }
            }
            Action::FrameStep => self.frame_step(true),
            Action::FrameBackStep => self.frame_step(false),
            Action::Previous => self.previous(),
            Action::Next => self.next(),
            Action::VolumeUp => self.adjust_volume(5.0),
            Action::VolumeDown => self.adjust_volume(-5.0),
            Action::ToggleMute => self.toggle_mute(),
            Action::SpeedDown => self.step_speed(false),
            Action::SpeedUp => self.step_speed(true),
            Action::SpeedReset => self.set_speed(1.0),
            Action::CycleSubtitles => self.cycle_subtitles(),
            Action::CycleAudio => self.cycle_audio(),
            Action::SubtitleDelayLess => self.adjust_sub_delay(-0.1),
            Action::SubtitleDelayMore => self.adjust_sub_delay(0.1),
            Action::Screenshot => self.screenshot(),
            Action::ToggleFullscreen => self.toggle_fullscreen(),
            Action::ToggleCompact => self.toggle_compact(),
            Action::Back => self.escape(),
            Action::OpenFile => self.pick_media(false),
            Action::OpenFolder => self.pick_folder(false),
            Action::OpenUrl => self.show_url_dialog(),
            Action::TogglePlaylist => self.toggle_playlist(),
            Action::MediaInfo => {
                if self.window.global::<Shell>().get_media_info_open() {
                    self.close_media_info();
                } else {
                    self.show_media_info();
                }
            }
            Action::Settings => self.open_settings(),
            Action::Quit => self.close_window(),
        }
    }

    /// Escape closes the topmost thing: a dialog, the playlist, full screen
    /// or the mini view.
    fn escape(&mut self) {
        let shell = self.window.global::<Shell>();
        if shell.get_url_dialog_open() {
            self.close_url_dialog();
        } else if shell.get_media_info_open() {
            self.close_media_info();
        } else if self.state.error.is_some() {
            self.dismiss_error();
        } else if shell.get_playlist_open() {
            shell.set_playlist_open(false);
        } else if self.window.window().is_fullscreen() {
            self.toggle_fullscreen();
        } else if shell.get_compact() {
            self.toggle_compact();
        }
    }
}

/// Whether holding the key down should repeat the action.
fn repeats(action: Action) -> bool {
    matches!(
        action,
        Action::SeekBackShort
            | Action::SeekForwardShort
            | Action::SeekBackLong
            | Action::SeekForwardLong
            | Action::FrameStep
            | Action::FrameBackStep
            | Action::VolumeUp
            | Action::VolumeDown
            | Action::SubtitleDelayLess
            | Action::SubtitleDelayMore
    )
}
