//! Opening media, the playlist, resume points and the recent list.

use std::path::{Path, PathBuf};
use std::time::Instant;

use slint::{ComponentHandle, ModelRc, VecModel};

use super::{App, Launch};
use crate::history::{Entry, Progress, is_finished, should_resume};
use crate::player::events::Request;
use crate::player::media::{MediaKind, Source, kind_of, redact_url, scan_folder};
use crate::player::mpv::EndReason;
use crate::player::state::RESTART_AFTER;
use crate::player::tracks::TrackKind;
use crate::player::{MAX_SPEED, MIN_SPEED};
use crate::playlist::{Item, Repeat, m3u};
use crate::utils::time::{format_duration_words, format_time};
use crate::{Library, Playback, PlaylistItem, RecentItem, Shell};

/// Folders can be huge; stop after this many files.
const MAX_FOLDER_ITEMS: usize = 5000;
const RECENT_LIMIT: usize = 12;

/// The key a file is remembered by: its path, or the address without
/// credentials, query or fragment.
fn history_key(source: &Source) -> String {
    match source {
        Source::File(path) => path.to_string_lossy().into_owned(),
        Source::Url(url) => redact_url(url),
    }
}

impl App {
    /// Open the files and addresses given on the command line.
    /// Play paths and URLs from a command line, from the beginning with
    /// `start_over`.
    pub(super) fn open_arguments(&mut self, arguments: Vec<String>, start_over: bool) {
        let mut sources = Vec::new();
        for argument in arguments {
            match Source::parse(&argument) {
                Ok(source) => sources.push(source),
                Err(error) => tracing::warn!(%error, "ignoring a command-line argument"),
            }
        }
        if !sources.is_empty() {
            self.open_with(sources, false, start_over);
        }
    }

    /// Another launch handed over its command line: show the window and do
    /// what it asked.
    pub(super) fn remote_launch(&mut self, launch: Launch) {
        self.raise_window();
        if !launch.media.is_empty() {
            self.open_arguments(launch.media, launch.no_resume);
        }
        if launch.fullscreen {
            self.enter_fullscreen();
        }
        if launch.settings {
            self.open_settings();
        }
    }

    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>, append: bool) {
        if let Some(folder) =
            paths.first().and_then(|path| if path.is_dir() { Some(path.as_path()) } else { path.parent() })
        {
            self.ui.last_folder = Some(folder.to_path_buf());
        }
        self.open_sources(paths.into_iter().map(Source::from_path).collect(), append);
    }

    /// Play `sources`, or add them to the playlist with `append`. Folders
    /// and playlists are expanded; subtitle files are added to the video.
    pub(super) fn open_sources(&mut self, sources: Vec<Source>, append: bool) {
        self.open_with(sources, append, false);
    }

    fn open_with(&mut self, sources: Vec<Source>, append: bool, start_over: bool) {
        let mut items = Vec::new();
        let mut subtitles = Vec::new();
        for source in sources {
            expand(source, &mut items, &mut subtitles);
        }
        for item in &mut items {
            item.start_over = start_over;
        }
        if items.is_empty() {
            if subtitles.is_empty() {
                let icon = self.icons().get_warning();
                self.osd(Some(icon), "Nothing playable was found");
            } else if self.state.has_media() {
                self.add_subtitles(subtitles);
            } else {
                let icon = self.icons().get_subtitles();
                self.osd(Some(icon), "Open a video first, then add subtitles");
            }
            return;
        }
        self.pending_subtitles = subtitles;
        if append && !self.playlist.is_empty() {
            let count = items.len();
            let first = self.playlist.append(items);
            if !self.state.has_media() {
                self.play_index(first);
            }
            let icon = self.icons().get_playlist();
            self.osd(
                Some(icon),
                if count == 1 { "Added to the playlist".to_owned() } else { format!("Added {count} items") },
            );
            self.push_playlist();
        } else {
            self.playlist.replace(items, 0);
            self.play_index(self.playlist.current().unwrap_or(0));
        }
    }

    pub(super) fn add_subtitles(&mut self, files: Vec<String>) {
        let count = files.len();
        for file in files {
            self.engine.add_subtitle(&file);
        }
        let icon = self.icons().get_subtitles();
        self.osd(Some(icon), if count == 1 { "Subtitle added".to_owned() } else { format!("{count} subtitles added") });
    }

    pub(super) fn open_url(&mut self, text: &str) {
        let shell = self.window.global::<Shell>();
        match Source::parse(text.trim()) {
            Ok(source @ Source::Url(_)) => {
                shell.set_url_dialog_open(false);
                shell.set_url_error("".into());
                self.open_sources(vec![source], false);
            }
            Ok(Source::File(_)) => shell.set_url_error("Enter an address such as https://example.com/video.mp4".into()),
            Err(error) => shell.set_url_error(error.to_string().into()),
        }
    }

    pub(super) fn show_url_dialog(&mut self) {
        let shell = self.window.global::<Shell>();
        shell.set_url_error("".into());
        shell.set_url_dialog_open(true);
    }

    pub(super) fn close_url_dialog(&mut self) {
        let shell = self.window.global::<Shell>();
        shell.set_url_dialog_open(false);
        shell.set_url_error("".into());
    }

    /// Start playing playlist entry `index`, resuming where it was left.
    pub(super) fn play_index(&mut self, index: usize) {
        self.save_progress();
        if !self.playlist.set_current(index) {
            return;
        }
        let Some(item) = self.playlist.current_item().cloned() else { return };
        if item.start_over
            && let Some(item) = self.playlist.item_mut(index)
        {
            item.start_over = false;
        }
        let key = history_key(&item.source);
        let mut start = None;
        self.pending_resume = None;
        if let Some(history) = &self.history {
            match history.resume_point(&key) {
                Ok(Some(mut point)) => {
                    // Not resuming only means starting from the beginning:
                    // the remembered tracks and speed still apply.
                    if item.start_over || !self.config.playback.resume {
                        point.position = None;
                    }
                    start = point.position;
                    self.pending_resume = Some(point);
                }
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "could not read the resume point"),
            }
            if let Err(error) = history.record_opened(&key, &item.title) {
                tracing::warn!(%error, "could not record the file in the history");
            }
        }
        tracing::info!(media = %item.source.redacted(), "opening");
        self.current_key = Some(key);
        self.awaiting_load = true;
        self.state.error = None;
        self.seeks.clear();
        self.engine.set_paused(!self.config.playback.autoplay);
        self.load(item.source.target(), start);
        if let Some(start) = start {
            let icon = self.icons().get_history();
            self.osd(Some(icon), format!("Resuming from {}", format_time(start)));
        }
        self.show_controls();
        self.refresh_recent();
        self.push_playlist();
    }

    /// Load now, or as soon as video output is ready: libmpv needs the
    /// render context before the first file.
    fn load(&mut self, target: String, start: Option<f64>) {
        if self.video_ready {
            self.engine.load(&target, start);
        } else {
            self.deferred_load = Some((target, start));
        }
    }

    /// Called once the video renderer exists (or failed to start).
    pub(super) fn video_output_ready(&mut self) {
        self.video_ready = true;
        if let Some((target, start)) = self.deferred_load.take() {
            self.engine.load(&target, start);
        }
    }

    pub(super) fn on_file_started(&mut self) {
        self.show_controls();
        self.note_file_started();
    }

    pub(super) fn on_file_loaded(&mut self) {
        self.awaiting_load = false;
        // libmpv puts these back to their values from when the previous file
        // started; use the defaults from the settings, which may have changed.
        self.engine.set_property("sub-delay", self.config.subtitles.delay);
        self.engine.set_property("audio-delay", self.config.audio.delay);
        self.engine.set_property("video-aspect-override", self.config.video.aspect_override());
        let resume = self.pending_resume.take();
        if self.config.playback.remember_speed {
            // A file with no speed remembered starts at the default one, not
            // at the speed the previous file was left at.
            let remembered = resume.as_ref().and_then(|point| point.speed).filter(|speed| speed.is_finite());
            let speed = remembered.unwrap_or(self.config.playback.default_speed);
            self.engine.set_speed(speed.clamp(MIN_SPEED, MAX_SPEED));
        }
        if let Some(point) = resume {
            if let Some(id) = point.audio_track {
                self.engine.set_audio_track(Some(id));
            }
            if let Some(id) = point.subtitle_track {
                self.engine.set_subtitle_track(Some(id));
            }
        }
        let subtitles = std::mem::take(&mut self.pending_subtitles);
        if !subtitles.is_empty() {
            self.add_subtitles(subtitles);
        }
        if self.window.global::<Shell>().get_media_info_open() {
            self.show_media_info();
        }
    }

    pub(super) fn on_file_ended(&mut self, reason: EndReason, error: Option<&str>) {
        if reason == EndReason::Error {
            self.awaiting_load = false;
            if !self.quitting {
                tracing::warn!(error = error.unwrap_or("unknown"), "playback failed");
            }
        }
    }

    /// The file played to its end (libmpv keeps it open, paused).
    pub(super) fn on_end_reached(&mut self) {
        self.save_progress();
        if !self.config.playback.autoplay_next {
            return;
        }
        match self.playlist.next_index(true) {
            Some(next) if Some(next) == self.playlist.current() && self.playlist.repeat() != Repeat::Off => {
                self.engine.seek_to(0.0, true);
                self.engine.set_paused(false);
            }
            Some(next) if Some(next) != self.playlist.current() => self.play_index(next),
            _ => {}
        }
    }

    pub(super) fn on_reply(&mut self, request: Request, error: Option<&str>) {
        match (request, error) {
            (Request::Seek, _) => {
                if error.is_some() {
                    self.on_seek_finished();
                }
            }
            (Request::AddSubtitle, Some(error)) => {
                tracing::warn!(%error, "could not add a subtitle file");
                let icon = self.icons().get_warning();
                self.osd(Some(icon), "Couldn't load the subtitle file");
            }
            (Request::Screenshot, None) => {
                let icon = self.icons().get_camera();
                let folder = self
                    .paths
                    .as_ref()
                    .and_then(|paths| paths.screenshot_dir.file_name().map(|name| name.to_string_lossy().into_owned()));
                self.osd(
                    Some(icon),
                    folder.map_or_else(
                        || "Screenshot saved".to_owned(),
                        |folder| format!("Screenshot saved to {folder}"),
                    ),
                );
            }
            (Request::Screenshot, Some(error)) => {
                tracing::warn!(%error, "screenshot failed");
                let icon = self.icons().get_warning();
                self.osd(Some(icon), "Couldn't save the screenshot");
            }
            _ => {}
        }
    }

    /// Write the current position to the history.
    pub(super) fn save_progress(&mut self) {
        self.last_progress_save = Instant::now();
        if self.awaiting_load || self.state.loading || !self.state.has_media() {
            return;
        }
        let (Some(history), Some(key)) = (&self.history, &self.current_key) else { return };
        let subtitles_on = self.state.subtitles_visible;
        let progress = Progress {
            position: self.state.position,
            duration: self.state.duration,
            speed: self.config.playback.remember_speed.then_some(self.state.speed),
            audio_track: self.state.selected(TrackKind::Audio).map(|track| track.id),
            subtitle_track: self.state.selected(TrackKind::Subtitle).filter(|_| subtitles_on).map(|track| track.id),
        };
        if let Err(error) = history.save_progress(key, &progress) {
            tracing::warn!(%error, "could not save the playback position");
        }
    }

    /// Keep the playlist entry's duration once it is known.
    pub(super) fn remember_duration(&mut self) {
        let Some(duration) = self.state.duration else { return };
        let Some(index) = self.playlist.current() else { return };
        if let Some(item) = self.playlist.item_mut(index)
            && item.duration.is_none()
        {
            item.duration = Some(duration);
            self.push_playlist();
        }
    }

    /// Go back a chapter, or a file once there are no chapters before this
    /// one. A few seconds into either restarts it instead.
    pub(super) fn previous(&mut self) {
        if let Some(chapter) = self.state.chapter_step(false) {
            self.step_to_chapter(chapter, false);
        } else if self.state.position > RESTART_AFTER || self.playlist.previous_index().is_none() {
            self.request_seek(0.0, true);
        } else if let Some(index) = self.playlist.previous_index() {
            self.play_index(index);
        }
    }

    /// Go to the next chapter, or the next file after the last chapter.
    pub(super) fn next(&mut self) {
        if let Some(chapter) = self.state.chapter_step(true) {
            self.step_to_chapter(chapter, true);
        } else if let Some(index) = self.playlist.next_index(false) {
            self.play_index(index);
        }
    }

    fn step_to_chapter(&mut self, index: usize, forward: bool) {
        self.engine.set_chapter(index);
        let icon = if forward { self.icons().get_next() } else { self.icons().get_previous() };
        let title = self.state.chapters[index].title.clone();
        self.osd(Some(icon), title);
    }

    /// Stop and return to the start screen.
    pub(super) fn go_back(&mut self) {
        self.save_progress();
        self.engine.stop();
        self.current_key = None;
        self.awaiting_load = false;
        self.deferred_load = None;
        let shell = self.window.global::<Shell>();
        shell.set_media_info_open(false);
        shell.set_playlist_open(false);
        if shell.get_compact() {
            self.toggle_compact();
        }
        if self.window.window().is_fullscreen() {
            self.toggle_fullscreen();
        }
        self.refresh_recent();
    }

    pub(super) fn toggle_playlist(&mut self) {
        let shell = self.window.global::<Shell>();
        let open = !shell.get_playlist_open();
        shell.set_playlist_open(open);
        if open {
            self.push_playlist();
        }
    }

    pub(super) fn play_from_list(&mut self, index: i32) {
        if let Ok(index) = usize::try_from(index) {
            self.play_index(index);
        }
    }

    pub(super) fn remove_from_list(&mut self, index: i32) {
        let Ok(index) = usize::try_from(index) else { return };
        // Removing the playing entry leaves the file playing; it just
        // leaves the list.
        self.playlist.remove(index);
        self.push_playlist();
    }

    pub(super) fn move_in_list(&mut self, from: i32, to: i32) {
        if let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to))
            && self.playlist.move_item(from, to)
        {
            self.push_playlist();
        }
    }

    pub(super) fn clear_list(&mut self) {
        self.playlist.clear();
        self.push_playlist();
    }

    /// Fill the playlist panel, applying the search filter.
    pub(super) fn push_playlist(&mut self) {
        let library = self.window.global::<Library>();
        let filter = library.get_filter().to_lowercase();
        let current = self.playlist.current();
        let items: Vec<PlaylistItem> = self
            .playlist
            .items()
            .iter()
            .enumerate()
            .filter(|(_, item)| filter.is_empty() || item.title.to_lowercase().contains(filter.trim()))
            .map(|(index, item)| PlaylistItem {
                index: index as i32,
                title: item.title.as_str().into(),
                detail: item_detail(item).into(),
                current: current == Some(index),
            })
            .collect();
        let current_row = items.iter().position(|item| item.current);
        library.set_items(ModelRc::new(VecModel::from(items)));
        library.set_current(current.map_or(-1, |index| index as i32));
        library.set_current_row(current_row.map_or(-1, |row| row as i32));
        library.set_summary(playlist_summary(self.playlist.items(), current).into());

        self.push_navigation();
        let playback = self.window.global::<Playback>();
        playback.set_repeat_mode(
            match self.playlist.repeat() {
                Repeat::Off => "off",
                Repeat::All => "all",
                Repeat::One => "one",
            }
            .into(),
        );
        playback.set_shuffle(self.playlist.shuffle());
        self.publish_media();
    }

    /// Enable the previous and next buttons.
    pub(super) fn push_navigation(&self) {
        let playback = self.window.global::<Playback>();
        let (previous, next) = self.navigation();
        playback.set_has_previous(previous);
        playback.set_has_next(next);
    }

    /// Whether "previous" and "next" can do anything: they move between
    /// chapters, then between files.
    pub(super) fn navigation(&self) -> (bool, bool) {
        let current = self.playlist.current();
        let chapters = self.state.seekable && !self.state.chapters.is_empty();
        let previous = chapters || self.playlist.previous_index().is_some();
        let next = self.state.chapter_step(true).is_some()
            || self.playlist.next_index(false).is_some_and(|next| Some(next) != current);
        (previous, next)
    }

    // ---- Recent -----------------------------------------------------------

    pub(super) fn refresh_recent(&mut self) {
        let entries = match &self.history {
            Some(history) => history.recent(RECENT_LIMIT).unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read the recent list");
                Vec::new()
            }),
            None => Vec::new(),
        };
        self.recent_keys = entries.iter().map(|entry| entry.key.clone()).collect();
        let items: Vec<RecentItem> = entries
            .iter()
            .map(|entry| RecentItem {
                title: entry.title.as_str().into(),
                detail: recent_detail(entry).into(),
                progress: entry.progress().filter(|_| !entry.finished).map_or(-1.0, |progress| progress as f32),
            })
            .collect();
        self.window.global::<Shell>().set_recent(ModelRc::new(VecModel::from(items)));
    }

    pub(super) fn open_recent(&mut self, index: i32) {
        let Some(key) = usize::try_from(index).ok().and_then(|index| self.recent_keys.get(index)).cloned() else {
            return;
        };
        match Source::parse(&key) {
            Ok(Source::File(path)) if !path.exists() => {
                let icon = self.icons().get_warning();
                self.osd(Some(icon), "That file is no longer there");
            }
            Ok(source) => self.open_sources(vec![source], false),
            Err(error) => tracing::warn!(%error, "a recent entry is not valid"),
        }
    }

    pub(super) fn remove_recent(&mut self, index: i32) {
        let Some(key) = usize::try_from(index).ok().and_then(|index| self.recent_keys.get(index)).cloned() else {
            return;
        };
        if let Some(history) = &self.history
            && let Err(error) = history.remove(&key)
        {
            tracing::warn!(%error, "could not remove a recent entry");
        }
        self.refresh_recent();
    }

    pub(super) fn clear_recent(&mut self) {
        if let Some(history) = &self.history
            && let Err(error) = history.clear()
        {
            tracing::warn!(%error, "could not clear the history");
        }
        self.refresh_recent();
    }
}

/// Add `source` to `items`, expanding folders and playlists. Subtitle files
/// go to `subtitles`.
fn expand(source: Source, items: &mut Vec<Item>, subtitles: &mut Vec<String>) {
    let Source::File(path) = &source else {
        items.push(Item::new(source));
        return;
    };
    if path.is_dir() {
        match scan_folder(path, true, MAX_FOLDER_ITEMS) {
            Ok(files) => items.extend(files.into_iter().map(|file| Item::new(Source::File(file)))),
            Err(error) => tracing::warn!(%error, "could not read a folder"),
        }
        return;
    }
    match kind_of(path) {
        Some(MediaKind::Subtitle) => subtitles.push(path.to_string_lossy().into_owned()),
        Some(MediaKind::Playlist) => match read_playlist(path) {
            Ok(entries) => items.extend(entries),
            Err(error) => tracing::warn!(%error, "could not read a playlist"),
        },
        // Unknown extensions are still offered to libmpv, which may know them.
        _ => items.push(Item::new(source)),
    }
}

pub(super) fn read_playlist(path: &Path) -> std::io::Result<Vec<Item>> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let base = path.parent().unwrap_or(Path::new("."));
    Ok(m3u::parse(&text, base))
}

fn item_detail(item: &Item) -> String {
    let duration = item.duration.map(format_time);
    let place = match &item.source {
        Source::File(path) => path.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()),
        Source::Url(url) => Some(redact_url(url)),
    };
    match (duration, place) {
        (Some(duration), Some(place)) => format!("{duration} · {place}"),
        (Some(duration), None) => duration,
        (None, Some(place)) => place,
        (None, None) => String::new(),
    }
}

fn playlist_summary(items: &[Item], current: Option<usize>) -> String {
    if items.is_empty() {
        return "No items".into();
    }
    let count = if items.len() == 1 { "1 item".to_owned() } else { format!("{} items", items.len()) };
    let position = current.map(|current| format!("{} of {} · ", current + 1, items.len())).unwrap_or_default();
    let total: Option<f64> = items.iter().map(|item| item.duration).sum();
    match total {
        Some(total) if total > 0.0 => format!("{position}{count} · {}", format_duration_words(total)),
        _ => format!("{position}{count}"),
    }
}

fn recent_detail(entry: &Entry) -> String {
    let length = entry.duration.map(format_duration_words);
    if entry.finished || is_finished(entry.position, entry.duration) {
        return match length {
            Some(length) => format!("Watched · {length}"),
            None => "Watched".into(),
        };
    }
    if should_resume(entry.position, entry.duration) {
        let left = entry.duration.map(|duration| format_duration_words((duration - entry.position).max(0.0)));
        return match left {
            Some(left) => format!("{left} left"),
            None => format!("Stopped at {}", format_time(entry.position)),
        };
    }
    length.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_remembered_without_secrets() {
        let source = Source::Url("https://user:pass@example.com/a/movie.mp4?token=abc".into());
        assert_eq!(history_key(&source), "https://example.com/a/movie.mp4");
    }

    #[test]
    fn summary_includes_position_and_total_length() {
        let mut first = Item::new(Source::File("/m/a.mkv".into()));
        first.duration = Some(1800.0);
        let mut second = Item::new(Source::File("/m/b.mkv".into()));
        second.duration = Some(1800.0);
        assert_eq!(playlist_summary(&[first.clone(), second], Some(0)), "1 of 2 · 2 items · 1 h");
        let unknown = Item::new(Source::File("/m/c.mkv".into()));
        assert_eq!(playlist_summary(&[first, unknown], None), "2 items");
    }
}
