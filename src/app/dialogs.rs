//! Native file dialogs. Each runs on its own thread so the window keeps
//! drawing (and the video keeps playing) while it is open; the result is
//! handed back to the UI thread.

use std::path::PathBuf;

use super::{App, library, with_app};
use crate::player::media::{AUDIO_EXTENSIONS, PLAYLIST_EXTENSIONS, SUBTITLE_EXTENSIONS, Source, VIDEO_EXTENSIONS};
use crate::playlist::m3u;

#[derive(Debug, Clone, Copy)]
enum Pick {
    Media { append: bool },
    Folder { append: bool },
    Subtitle,
    ImportPlaylist,
    ExportPlaylist,
}

enum Picked {
    Files(Vec<PathBuf>),
    File(PathBuf),
}

impl App {
    pub(super) fn pick_media(&mut self, append: bool) {
        self.run_dialog(Pick::Media { append }, None);
    }

    pub(super) fn pick_folder(&mut self, append: bool) {
        self.run_dialog(Pick::Folder { append }, None);
    }

    pub(super) fn pick_subtitle(&mut self) {
        if self.state.has_media() {
            self.run_dialog(Pick::Subtitle, None);
        }
    }

    pub(super) fn pick_playlist_import(&mut self) {
        self.run_dialog(Pick::ImportPlaylist, None);
    }

    pub(super) fn pick_playlist_export(&mut self) {
        if self.playlist.is_empty() {
            return;
        }
        let text = m3u::write(self.playlist.items());
        self.run_dialog(Pick::ExportPlaylist, Some(text));
    }

    fn start_folder(&self) -> Option<PathBuf> {
        let playing = self.playlist.current_item().and_then(|item| match &item.source {
            Source::File(path) => path.parent().map(PathBuf::from),
            Source::Url(_) => None,
        });
        playing.or_else(|| self.ui.last_folder.clone()).filter(|folder| folder.is_dir())
    }

    fn run_dialog(&mut self, pick: Pick, contents: Option<String>) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let folder = self.start_folder();
        let spawned = std::thread::Builder::new().name("file-dialog".into()).spawn(move || {
            let picked = show(pick, folder, contents);
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |app| {
                    app.dialog_open = false;
                    if let Some(picked) = picked {
                        app.dialog_finished(pick, picked);
                    }
                });
            });
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "could not open a file dialog");
            self.dialog_open = false;
        }
    }

    fn dialog_finished(&mut self, pick: Pick, picked: Picked) {
        match (pick, picked) {
            (Pick::Media { append } | Pick::Folder { append }, Picked::Files(paths)) => self.open_paths(paths, append),
            (Pick::Subtitle, Picked::File(path)) => self.add_subtitles(vec![path.to_string_lossy().into_owned()]),
            (Pick::ImportPlaylist, Picked::File(path)) => match library::read_playlist(&path) {
                Ok(items) if !items.is_empty() => {
                    let count = items.len();
                    let first = self.playlist.append(items);
                    if !self.state.has_media() {
                        self.play_index(first);
                    }
                    self.push_playlist();
                    let icon = self.icons().get_playlist();
                    self.osd(Some(icon), format!("Imported {count} items"));
                }
                Ok(_) => {
                    let icon = self.icons().get_warning();
                    self.osd(Some(icon), "The playlist is empty");
                }
                Err(error) => {
                    tracing::warn!(%error, "could not read the playlist");
                    let icon = self.icons().get_warning();
                    self.osd(Some(icon), "Couldn't read the playlist");
                }
            },
            (Pick::ExportPlaylist, Picked::File(path)) => {
                let icon = self.icons().get_save();
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                self.osd(Some(icon), format!("Saved {name}"));
            }
            _ => {}
        }
    }
}

fn media_extensions() -> Vec<&'static str> {
    VIDEO_EXTENSIONS.iter().chain(AUDIO_EXTENSIONS).chain(PLAYLIST_EXTENSIONS).copied().collect()
}

/// Show the dialog (blocking this helper thread) and return the choice.
fn show(pick: Pick, folder: Option<PathBuf>, contents: Option<String>) -> Option<Picked> {
    let mut dialog = rfd::FileDialog::new();
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    match pick {
        Pick::Media { .. } => dialog
            .set_title("Open media")
            .add_filter("Media files", &media_extensions())
            .add_filter("Video", VIDEO_EXTENSIONS)
            .add_filter("Audio", AUDIO_EXTENSIONS)
            .add_filter("Playlists", PLAYLIST_EXTENSIONS)
            .add_filter("All files", &["*"])
            .pick_files()
            .map(Picked::Files),
        Pick::Folder { .. } => dialog.set_title("Open folder").pick_folder().map(|folder| Picked::Files(vec![folder])),
        Pick::Subtitle => dialog
            .set_title("Add subtitles")
            .add_filter("Subtitles", SUBTITLE_EXTENSIONS)
            .add_filter("All files", &["*"])
            .pick_file()
            .map(Picked::File),
        Pick::ImportPlaylist => dialog
            .set_title("Import playlist")
            .add_filter("Playlists", PLAYLIST_EXTENSIONS)
            .pick_file()
            .map(Picked::File),
        Pick::ExportPlaylist => {
            let path = dialog
                .set_title("Save playlist")
                .add_filter("M3U playlist", &["m3u8"])
                .set_file_name("Playlist.m3u8")
                .save_file()?;
            let text = contents.unwrap_or_default();
            match crate::config::atomic::write(&path, text.as_bytes()) {
                Ok(()) => Some(Picked::File(path)),
                Err(error) => {
                    tracing::warn!(%error, "could not save the playlist");
                    None
                }
            }
        }
    }
}
