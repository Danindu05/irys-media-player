//! Connects the UI's callbacks to the application and keeps the window's
//! globals in step with the playback state.

use std::time::Duration;

use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, SharedString, VecModel};

use super::{App, query, with_app};
use crate::config::{Accent, Config, ThemeMode};
use crate::player::state::Changes;
use crate::player::tracks::{Track, TrackKind};
use crate::ui::shortcuts::Action;
use crate::utils::time::format_time;
use crate::{AppWindow, ChapterItem, Library, Playback, RangeItem, Shell, Theme, TrackItem};

pub(super) fn connect(window: &AppWindow) {
    let playback = window.global::<Playback>();
    playback.on_play_pause(|| with_app(App::toggle_pause));
    playback.on_stop(|| with_app(App::stop));
    playback.on_seek_to(|seconds, final_seek| with_app(move |app| app.seek_from_ui(f64::from(seconds), final_seek)));
    playback.on_seek_by(|seconds| with_app(move |app| app.seek_relative(f64::from(seconds))));
    playback.on_set_volume(|volume| with_app(move |app| app.set_volume(f64::from(volume), false)));
    playback.on_toggle_mute(|| with_app(App::toggle_mute));
    playback.on_set_speed(|speed| with_app(move |app| app.set_speed(f64::from(speed))));
    playback.on_select_audio(|id| with_app(move |app| app.select_audio(i64::from(id))));
    playback.on_select_subtitle(|id| with_app(move |app| app.select_subtitle((id >= 0).then_some(i64::from(id)))));
    playback.on_load_subtitle(|| with_app(App::pick_subtitle));
    playback.on_previous(|| with_app(App::previous));
    playback.on_next(|| with_app(App::next));
    playback.on_select_chapter(|index| with_app(move |app| app.select_chapter(index)));
    playback.on_frame_step(|forward| with_app(move |app| app.frame_step(forward)));
    playback.on_screenshot(|| with_app(App::screenshot));
    playback.on_cycle_repeat(|| with_app(App::cycle_repeat));
    playback.on_toggle_shuffle(|| with_app(App::toggle_shuffle));
    playback.on_adjust_sub_delay(|delta| with_app(move |app| app.adjust_sub_delay(f64::from(delta))));
    playback.on_adjust_audio_delay(|delta| with_app(move |app| app.adjust_audio_delay(f64::from(delta))));
    playback.on_adjust_sub_scale(|delta| with_app(move |app| app.adjust_sub_scale(f64::from(delta))));
    playback.on_set_aspect(|aspect| with_app(move |app| app.set_aspect(&aspect)));
    playback.on_rotate(|| with_app(App::rotate));
    playback.on_adjust_zoom(|delta| with_app(move |app| app.adjust_zoom(f64::from(delta))));
    playback.on_reset_video(|| with_app(App::reset_video));
    playback.on_dismiss_error(|| with_app(App::dismiss_error));
    playback.on_chapter_title(|seconds| query(SharedString::new(), move |app| app.chapter_title(f64::from(seconds))));

    let shell = window.global::<Shell>();
    shell.on_open_files(|| with_app(|app| app.pick_media(false)));
    shell.on_open_folder(|| with_app(|app| app.pick_folder(false)));
    shell.on_show_url_dialog(|| with_app(App::show_url_dialog));
    shell.on_open_url(|url| with_app(move |app| app.open_url(&url)));
    shell.on_close_url_dialog(|| with_app(App::close_url_dialog));
    shell.on_open_recent(|index| with_app(move |app| app.open_recent(index)));
    shell.on_remove_recent(|index| with_app(move |app| app.remove_recent(index)));
    shell.on_clear_recent(|| with_app(App::clear_recent));
    shell.on_back(|| with_app(App::go_back));
    shell.on_toggle_fullscreen(|| with_app(App::toggle_fullscreen));
    shell.on_toggle_compact(|| with_app(App::toggle_compact));
    shell.on_controls_cover(|height| with_app(move |app| app.set_controls_cover(height)));
    shell.on_toggle_playlist(|| with_app(App::toggle_playlist));
    shell.on_open_settings(|| with_app(App::open_settings));
    shell.on_show_media_info(|| with_app(App::show_media_info));
    shell.on_close_media_info(|| with_app(App::close_media_info));
    shell.on_minimize(|| with_app(App::minimize));
    shell.on_toggle_maximize(|| with_app(App::toggle_maximize));
    shell.on_close(|| with_app(App::close_window));
    shell.on_quit(|| with_app(App::close_window));
    shell.on_video_clicked(|| with_app(App::video_clicked));
    shell.on_video_double_clicked(|| with_app(App::video_double_clicked));
    shell.on_wheel(|delta| with_app(move |app| app.wheel(delta)));
    shell.on_key_pressed(|text, ctrl, shift, alt, meta, repeat| {
        query(false, move |app| app.key_pressed(&text, ctrl, shift, alt, meta, repeat))
    });
    let weak = window.as_weak();
    shell.on_move_focus(move |forward| {
        let weak = weak.clone();
        // Slint has no call that moves the focus as Tab does, so send it a
        // Tab, once the key press that asked for one has been handled.
        slint::Timer::single_shot(Duration::ZERO, move || {
            let Some(window) = weak.upgrade() else { return };
            let key = SharedString::from(if forward { Key::Tab } else { Key::Backtab });
            window.window().dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
            window.window().dispatch_event(WindowEvent::KeyReleased { text: key });
        });
    });
    let weak = window.as_weak();
    shell.on_refresh_cursor(move || {
        let weak = weak.clone();
        // Slint sets the mouse cursor only while it handles a pointer event,
        // so the pointer would stay in view on a still mouse. Send a move to
        // where the pointer already is.
        slint::Timer::single_shot(Duration::ZERO, move || {
            let Some(window) = weak.upgrade() else { return };
            let shell = window.global::<Shell>();
            if shell.get_pointer_inside() {
                let position = LogicalPosition::new(shell.get_pointer_x(), shell.get_pointer_y());
                window.window().dispatch_event(WindowEvent::PointerMoved { position });
            }
        });
    });

    let library = window.global::<Library>();
    library.on_play(|index| with_app(move |app| app.play_from_list(index)));
    library.on_remove(|index| with_app(move |app| app.remove_from_list(index)));
    library.on_move(|from, to| with_app(move |app| app.move_in_list(from, to)));
    library.on_clear(|| with_app(App::clear_list));
    library.on_add_files(|| with_app(|app| app.pick_media(true)));
    library.on_add_folder(|| with_app(|app| app.pick_folder(true)));
    library.on_import(|| with_app(App::pick_playlist_import));
    library.on_export(|| with_app(App::pick_playlist_export));
    library.on_filter_changed(|_| with_app(App::push_playlist));
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn track_item(track: &Track) -> TrackItem {
    TrackItem {
        id: i32::try_from(track.id).unwrap_or(-1),
        label: track.label().into(),
        detail: track.detail().into(),
        selected: track.selected,
    }
}

impl App {
    /// Copy settings that the UI shows or uses into its globals.
    pub(super) fn apply_settings(&mut self) {
        apply_theme(&self.window.global::<Theme>(), &self.config, self.system_dark);
        self.apply_settings_theme();

        let shell = self.window.global::<Shell>();
        shell.set_version(env!("CARGO_PKG_VERSION").into());
        shell.set_custom_titlebar(self.config.general.custom_title_bar);
        shell.set_hide_cursor(self.config.interface.hide_cursor);
        shell.set_click_to_pause(self.config.interface.click_to_pause);
        shell.set_wheel_volume(self.config.interface.wheel_volume);
        shell.set_show_recent(self.config.interface.show_recent && self.history.is_some());
        let key = |action| self.keymap.keys_for(action).into_iter().next().unwrap_or_default();
        shell.set_key_play_pause(key(Action::PlayPause).into());
        shell.set_key_fullscreen(key(Action::ToggleFullscreen).into());
        shell.set_key_mute(key(Action::ToggleMute).into());
        shell.set_key_open(key(Action::OpenFile).into());
        shell.set_key_playlist(key(Action::TogglePlaylist).into());
        shell.set_key_settings(key(Action::Settings).into());
        shell.set_key_screenshot(key(Action::Screenshot).into());
        shell.set_key_compact(key(Action::ToggleCompact).into());

        let playback = self.window.global::<Playback>();
        playback.set_show_remaining(self.ui.show_remaining || self.config.interface.show_remaining);
        playback.set_seek_short(self.config.playback.seek_short as f32);
        playback.set_seek_long(self.config.playback.seek_long as f32);
    }

    /// Bring the UI up to date with the playback state. Lists are rebuilt
    /// only when `changes` says they changed.
    pub(super) fn push_state(&mut self, changes: &Changes) {
        let playback = self.window.global::<Playback>();
        let state = &self.state;
        let has_media = state.has_media();
        playback.set_has_media(has_media);
        playback.set_loading(state.loading);
        playback.set_paused(state.paused);
        playback.set_ended(state.ended && !state.loading);
        playback.set_buffering(state.buffering.is_some() && !state.loading);
        playback.set_buffering_percent(state.buffering.unwrap_or(0) as i32);
        // Cover art counts as video: it is shown like a picture.
        playback.set_has_video(state.selected(TrackKind::Video).is_some());
        playback.set_position(state.position as f32);
        playback.set_duration(state.duration.unwrap_or(0.0) as f32);
        playback.set_seekable(state.seekable);
        playback.set_volume(state.volume as f32);
        playback.set_muted(state.muted);
        playback.set_speed(state.speed as f32);
        playback.set_sub_delay(state.sub_delay as f32);
        playback.set_audio_delay(state.audio_delay as f32);
        playback.set_sub_scale(self.sub_scale as f32);
        playback.set_rotation(state.rotation as i32);
        playback.set_zoom(state.zoom as f32);
        playback.set_aspect(aspect_label(&state.aspect).into());
        playback.set_subtitles_off(!state.subtitles_visible || state.selected(TrackKind::Subtitle).is_none());
        playback.set_chapter(state.chapter.map_or(-1, |chapter| chapter as i32));

        if changes.tracks {
            let audio: Vec<TrackItem> = state.tracks_of(TrackKind::Audio).map(track_item).collect();
            let subtitles: Vec<TrackItem> = state.tracks_of(TrackKind::Subtitle).map(track_item).collect();
            playback.set_audio_tracks(model(audio));
            playback.set_subtitle_tracks(model(subtitles));
        }
        if changes.chapters {
            let chapters: Vec<ChapterItem> = state
                .chapters
                .iter()
                .map(|chapter| ChapterItem {
                    title: chapter.title.as_str().into(),
                    start: chapter.start as f32,
                    time: format_time(chapter.start).into(),
                })
                .collect();
            playback.set_chapters(model(chapters));
        }
        if changes.buffered || changes.media {
            let ranges: Vec<RangeItem> = match state.duration {
                Some(duration) => state
                    .buffered
                    .iter()
                    .map(|(start, end)| RangeItem {
                        start: (start / duration).clamp(0.0, 1.0) as f32,
                        end: (end / duration).clamp(0.0, 1.0) as f32,
                    })
                    .collect(),
                None => Vec::new(),
            };
            playback.set_buffered(model(ranges));
        }
        if changes.media {
            let title = self.display_title();
            playback.set_title(title.as_str().into());
            playback.set_subtitle(self.media_detail().into());
            let window_title =
                if has_media && !title.is_empty() { format!("{title} – Irys Player") } else { "Irys Player".into() };
            self.window.global::<Shell>().set_window_title(window_title.into());
        }
        let (error_title, error_detail) = self.error_text();
        playback.set_error_title(error_title.into());
        playback.set_error_detail(error_detail.into());
        self.push_navigation();
        if changes.media {
            self.remember_duration();
        }
        self.publish_media();
        self.keep_awake.set(self.state.video_playing());
    }

    fn display_title(&self) -> String {
        let name = self.playlist.current_item().map(|item| item.title.as_str()).unwrap_or_default();
        choose_title(name, &self.state.title, self.state.path.as_deref())
    }

    /// A short line next to the title: picture size and playlist position.
    fn media_detail(&self) -> String {
        let mut parts = Vec::new();
        if let Some(track) = self.state.selected(TrackKind::Video).filter(|track| !track.image)
            && let Some((width, height)) = track.width.zip(track.height).or(self.state.video_size())
            && width > 0
            && height > 0
        {
            parts.push(resolution_label(width, height));
        }
        if self.playlist.len() > 1
            && let Some(current) = self.playlist.current()
        {
            parts.push(format!("{} of {}", current + 1, self.playlist.len()));
        }
        parts.join(" · ")
    }

    fn error_text(&self) -> (String, String) {
        let Some(error) = &self.state.error else { return (String::new(), String::new()) };
        let name = self.playlist.current_item().map(|item| item.source.display_name()).unwrap_or_default();
        let reason = match error.as_str() {
            "unrecognized file format" => "The file format isn't recognized.".to_owned(),
            "loading failed" => {
                "The file couldn't be opened. It may have been moved, or the address is unreachable.".to_owned()
            }
            "no audio or video data played" => "The file has no audio or video that can be played.".to_owned(),
            other => format!("{}.", capitalize(other)),
        };
        let detail = if name.is_empty() { reason } else { format!("{name}\n{reason}") };
        ("Can't play this file".into(), detail)
    }

    /// Title of the chapter playing at `seconds`, for the timeline bubble.
    pub(super) fn chapter_title(&self, seconds: f64) -> SharedString {
        self.state
            .chapter_at(seconds)
            .and_then(|index| self.state.chapters.get(index))
            .map_or_else(SharedString::new, |chapter| chapter.title.as_str().into())
    }
}

/// Apply the theme settings to one window's `Theme`. With the system theme,
/// `system_dark` is used once the window system has reported it.
pub(super) fn apply_theme(theme: &Theme<'_>, config: &Config, system_dark: Option<bool>) {
    theme.set_dark(match config.general.theme {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_dark.unwrap_or(true),
    });
    theme.set_accent_index(match config.interface.accent {
        Accent::Blue => 0,
        Accent::Indigo => 1,
        Accent::Violet => 2,
        Accent::Teal => 3,
        Accent::Rose => 4,
        Accent::Amber => 5,
    });
    theme.set_animations(config.interface.animations);
}

fn aspect_label(value: &str) -> &str {
    match value {
        "" | "-1" | "-1.000000" => "Auto",
        "16:9" | "1.777778" => "16:9",
        "4:3" | "1.333333" => "4:3",
        "21:9" | "2.333333" => "21:9",
        "2.35:1" | "2.350000" => "2.35:1",
        "1:1" | "1.000000" => "1:1",
        other => other,
    }
}

/// The usual name of a picture size. Films cropped to a wide shape keep the
/// name of the frame they came from, so 1920 × 800 is 1080p, not 720p: the
/// lines counted are those of a 16:9 frame as wide as the picture, when that
/// is taller. The long side counts as the width, for upright pictures.
fn resolution_label(width: i64, height: i64) -> String {
    let (long, short) = (width.max(height), width.min(height));
    match short.max(long * 9 / 16) {
        h if h >= 4000 => "8K".into(),
        h if h >= 2000 => "4K".into(),
        h if h >= 1400 => "1440p".into(),
        h if h >= 1000 => "1080p".into(),
        h if h >= 700 => "720p".into(),
        h if h >= 560 => "576p".into(),
        h if h >= 460 => "480p".into(),
        h => format!("{h}p"),
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The title to show: the file's own title when it has one, otherwise the
/// playlist entry's `name` (the file name without its extension). libmpv
/// gives the file name as the title of files without one.
pub(super) fn choose_title(name: &str, media_title: &str, path: Option<&str>) -> String {
    let media_title = media_title.trim();
    let is_file_name = path
        .and_then(|path| std::path::Path::new(path).file_name())
        .is_some_and(|file_name| file_name.to_string_lossy() == media_title);
    if media_title.is_empty() || (is_file_name && !name.is_empty()) { name.to_owned() } else { media_title.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_files_own_title() {
        let path = Some("/films/Film.2024.mkv");
        assert_eq!(choose_title("Film.2024", "The Film", path), "The Film");
        assert_eq!(choose_title("Film.2024", "Film.2024.mkv", path), "Film.2024");
        assert_eq!(choose_title("Film.2024", "  ", path), "Film.2024");
        assert_eq!(choose_title("", "Film.2024.mkv", path), "Film.2024.mkv");
    }

    #[test]
    fn aspect_labels_cover_mpv_spellings() {
        assert_eq!(aspect_label("-1.000000"), "Auto");
        assert_eq!(aspect_label("1.777778"), "16:9");
        assert_eq!(aspect_label("2.35:1"), "2.35:1");
    }

    #[test]
    fn resolution_labels() {
        assert_eq!(resolution_label(7680, 4320), "8K");
        assert_eq!(resolution_label(3840, 2160), "4K");
        assert_eq!(resolution_label(1920, 1080), "1080p");
        assert_eq!(resolution_label(1280, 720), "720p");
        assert_eq!(resolution_label(720, 576), "576p");
        assert_eq!(resolution_label(720, 480), "480p");
        assert_eq!(resolution_label(640, 360), "360p");
    }

    #[test]
    fn wide_films_keep_the_name_of_their_frame() {
        assert_eq!(resolution_label(1920, 800), "1080p");
        assert_eq!(resolution_label(1920, 1036), "1080p");
        assert_eq!(resolution_label(3840, 1600), "4K");
        assert_eq!(resolution_label(1280, 536), "720p");
        assert_eq!(resolution_label(640, 272), "360p");
    }

    #[test]
    fn narrow_and_upright_pictures_count_their_long_side() {
        assert_eq!(resolution_label(1440, 1080), "1080p");
        assert_eq!(resolution_label(1080, 1920), "1080p");
        assert_eq!(resolution_label(720, 1280), "720p");
    }
}
