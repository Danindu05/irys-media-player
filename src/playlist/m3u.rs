//! Reading and writing M3U/M3U8 playlists.
//!
//! Entries are validated like any other user input: relative paths are
//! resolved against the playlist's folder and only allowed URL schemes are
//! accepted. Invalid lines are skipped, not fatal.

use std::path::Path;

use super::Item;
use crate::player::media::Source;

/// Parse playlist text. `base` is the folder containing the playlist.
pub fn parse(text: &str, base: &Path) -> Vec<Item> {
    let mut items = Vec::new();
    let mut pending: Option<(Option<f64>, String)> = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            let (duration, title) = info.split_once(',').unwrap_or((info, ""));
            // Attributes such as `tvg-id="…"` may follow the duration.
            let duration = duration.split_whitespace().next().and_then(|value| value.parse::<f64>().ok());
            pending = Some((duration.filter(|value| *value > 0.0), title.trim().to_owned()));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let source = if line.contains("://") || line.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("file:")) {
            match Source::parse(line) {
                Ok(source) => source,
                Err(error) => {
                    tracing::debug!(%error, "skipping a playlist entry");
                    pending = None;
                    continue;
                }
            }
        } else {
            // Paths are relative to the playlist, not the working directory.
            let normalized = if cfg!(windows) { line.to_owned() } else { line.replace('\\', "/") };
            let path = Path::new(&normalized);
            Source::File(if path.is_absolute() { path.to_path_buf() } else { base.join(path) })
        };
        let mut item = Item::new(source);
        if let Some((duration, title)) = pending.take() {
            item.duration = duration;
            if !title.is_empty() {
                item.title = title;
            }
        }
        items.push(item);
    }
    items
}

/// Serialize items as an extended M3U8 playlist (UTF-8).
pub fn write(items: &[Item]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for item in items {
        let duration = item.duration.map_or(-1, |seconds| seconds.round() as i64);
        let title = item.title.replace(['\n', '\r'], " ");
        out.push_str(&format!("#EXTINF:{duration},{title}\n{}\n", item.source.target()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_extended_playlists() {
        let text = "\u{feff}#EXTM3U\n#EXTINF:123,The Opening\nfilms/a.mkv\n\n#EXTINF:-1 tvg-id=\"x\",Live\nhttps://example.com/live.m3u8\n# comment\n/abs/b.mp4\nedl://bad\n";
        let items = parse(text, Path::new("/lists"));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].source, Source::File(PathBuf::from("/lists/films/a.mkv")));
        assert_eq!(items[0].title, "The Opening");
        assert_eq!(items[0].duration, Some(123.0));
        assert_eq!(items[1].source, Source::Url("https://example.com/live.m3u8".into()));
        assert_eq!(items[1].title, "Live");
        assert_eq!(items[1].duration, None);
        assert_eq!(items[2].source, Source::File(PathBuf::from("/abs/b.mp4")));
        assert_eq!(items[2].title, "b");
    }

    #[test]
    fn info_lines_do_not_leak_past_skipped_entries() {
        let items = parse("#EXTINF:10,Skipped\nlavf://x\nreal.mkv\n", Path::new("/d"));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "real");
    }

    #[test]
    fn round_trips_through_text() {
        let mut first = Item::new(Source::File("/media/one.mkv".into()));
        first.duration = Some(61.6);
        let second = Item::new(Source::Url("https://example.com/two.mp4".into()));
        let text = write(&[first, second]);
        assert!(text.starts_with("#EXTM3U\n#EXTINF:62,one\n/media/one.mkv\n"));
        let items = parse(&text, Path::new("/"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "one");
        assert_eq!(items[1].source, Source::Url("https://example.com/two.mp4".into()));
    }
}
