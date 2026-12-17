//! The media information dialog. Values come from libmpv as reported for
//! the open file; anything libmpv does not report is left out rather than
//! guessed. The queries block, so they run on a helper thread.

use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, VecModel};

use super::{App, with_app};
use crate::player::media::{Source, redact_url};
use crate::player::mpv::Mpv;
use crate::player::node::Node;
use crate::player::tracks::{Track, TrackKind, channel_layout_name, codec_name, language_name};
use crate::utils::time::format_time;
use crate::{InfoRow, InfoSection, Shell};

type Section = (String, Vec<(String, String)>);

/// What the UI thread already knows when the dialog opens.
struct Snapshot {
    title: String,
    location: Option<String>,
    duration: Option<f64>,
    chapters: usize,
    tracks: Vec<Track>,
}

impl App {
    pub(super) fn show_media_info(&mut self) {
        if !self.state.has_media() {
            return;
        }
        let shell = self.window.global::<Shell>();
        shell.set_media_info(ModelRc::new(VecModel::from(Vec::<InfoSection>::new())));
        shell.set_media_info_open(true);

        self.info_request += 1;
        let request = self.info_request;
        let location = self.playlist.current_item().map(|item| match &item.source {
            Source::File(path) => path.to_string_lossy().into_owned(),
            Source::Url(url) => redact_url(url),
        });
        let snapshot = Snapshot {
            title: self.window.global::<crate::Playback>().get_title().to_string(),
            location,
            duration: self.state.duration,
            chapters: self.state.chapters.len(),
            tracks: self.state.tracks.clone(),
        };
        let mpv = self.engine.mpv().clone();
        let spawned = std::thread::Builder::new().name("media-info".into()).spawn(move || {
            let sections = collect(&mpv, snapshot);
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |app| {
                    if app.info_request == request {
                        app.set_media_info(sections);
                    }
                });
            });
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "could not collect media information");
        }
    }

    pub(super) fn close_media_info(&mut self) {
        self.info_request += 1;
        self.window.global::<Shell>().set_media_info_open(false);
    }

    fn set_media_info(&mut self, sections: Vec<Section>) {
        let sections: Vec<InfoSection> = sections
            .into_iter()
            .map(|(title, rows)| InfoSection {
                title: title.into(),
                rows: ModelRc::new(VecModel::from(
                    rows.into_iter()
                        .map(|(label, value)| InfoRow { label: label.into(), value: value.into() })
                        .collect::<Vec<_>>(),
                )),
            })
            .collect();
        self.window.global::<Shell>().set_media_info(ModelRc::new(VecModel::from(sections)));
    }
}

fn collect(mpv: &Arc<Mpv>, snapshot: Snapshot) -> Vec<Section> {
    let string = |name: &str| mpv.get_string(name).ok().filter(|value| !value.is_empty());
    let number = |name: &str| mpv.get_f64(name).ok().filter(|value| value.is_finite());
    let node = |name: &str| mpv.get_node(name).ok();

    let mut sections = Vec::new();

    let mut file = Vec::new();
    push(&mut file, "Title", Some(snapshot.title).filter(|title| !title.is_empty()));
    push(&mut file, "Location", snapshot.location);
    push(&mut file, "Container", string("file-format"));
    push(&mut file, "Size", node("file-size").and_then(|size| size.as_i64()).map(human_size));
    push(&mut file, "Duration", snapshot.duration.map(format_time));
    if snapshot.chapters > 0 {
        push(&mut file, "Chapters", Some(snapshot.chapters.to_string()));
    }
    sections.push(("File".to_owned(), file));

    let video_track = snapshot.tracks.iter().find(|track| track.is(TrackKind::Video) && track.selected);
    if let Some(track) = video_track {
        let params = node("video-params");
        let field = |name: &str| params.as_ref().and_then(|params| params.get(name));
        let text_field = |name: &str| field(name).and_then(Node::as_str).map(str::to_owned);
        let mut video = Vec::new();
        push(&mut video, "Codec", track.codec.as_deref().map(codec_name));
        let width = field("w").and_then(Node::as_i64).or(track.width);
        let height = field("h").and_then(Node::as_i64).or(track.height);
        if let (Some(width), Some(height)) = (width, height) {
            push(&mut video, "Resolution", Some(format!("{width} × {height}")));
        }
        if let (Some(width), Some(height)) = (field("dw").and_then(Node::as_i64), field("dh").and_then(Node::as_i64))
            && (Some(width), Some(height)) != (track.width, track.height)
        {
            push(&mut video, "Display size", Some(format!("{width} × {height}")));
        }
        push(&mut video, "Aspect ratio", field("aspect").and_then(Node::as_f64).map(aspect_name));
        let fps = number("container-fps").or(track.fps);
        push(&mut video, "Frame rate", fps.map(|fps| format!("{} fps", trim_number(fps, 3))));
        let pixel_format = text_field("pixelformat");
        push(&mut video, "Bit depth", pixel_format.as_deref().and_then(bit_depth).map(|depth| format!("{depth}-bit")));
        push(&mut video, "Pixel format", pixel_format);
        push(&mut video, "Colour primaries", text_field("primaries"));
        let gamma = text_field("gamma");
        push(&mut video, "Dynamic range", gamma.as_deref().map(dynamic_range));
        push(&mut video, "Transfer", gamma);
        push(&mut video, "Matrix", text_field("colormatrix"));
        push(&mut video, "Bitrate", number("video-bitrate").filter(|rate| *rate > 0.0).map(bitrate));
        let decoding = string("hwdec-current").filter(|hwdec| hwdec != "no");
        push(
            &mut video,
            "Decoding",
            Some(decoding.map_or_else(|| "Software".to_owned(), |hwdec| format!("Hardware ({hwdec})"))),
        );
        sections.push(("Video".to_owned(), video));
    }

    let audio_track = snapshot.tracks.iter().find(|track| track.is(TrackKind::Audio) && track.selected);
    if let Some(track) = audio_track {
        let params = node("audio-params");
        let field = |name: &str| params.as_ref().and_then(|params| params.get(name));
        let mut audio = Vec::new();
        push(&mut audio, "Track", Some(track.label()));
        push(&mut audio, "Codec", track.codec.as_deref().map(codec_name));
        let channels = field("channel-count").and_then(Node::as_i64).or(track.channels);
        push(&mut audio, "Channels", channels.map(channel_layout_name));
        let rate = field("samplerate").and_then(Node::as_i64).or(track.sample_rate);
        push(&mut audio, "Sample rate", rate.map(|rate| format!("{} kHz", trim_number(rate as f64 / 1000.0, 1))));
        push(&mut audio, "Language", track.language.as_deref().and_then(language_name).map(str::to_owned));
        push(&mut audio, "Bitrate", number("audio-bitrate").filter(|rate| *rate > 0.0).map(bitrate));
        let others = snapshot.tracks.iter().filter(|track| track.is(TrackKind::Audio)).count();
        if others > 1 {
            push(&mut audio, "Audio tracks", Some(others.to_string()));
        }
        sections.push(("Audio".to_owned(), audio));
    }

    let subtitles: Vec<(String, String)> = snapshot
        .tracks
        .iter()
        .filter(|track| track.is(TrackKind::Subtitle))
        .map(|track| {
            let mut detail = track.detail();
            if track.selected {
                detail = if detail.is_empty() { "Showing".into() } else { format!("{detail} · Showing") };
            }
            (track.label(), detail)
        })
        .collect();
    if !subtitles.is_empty() {
        sections.push(("Subtitles".to_owned(), subtitles));
    }
    sections
}

fn push(rows: &mut Vec<(String, String)>, label: &str, value: Option<String>) {
    if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
        rows.push((label.to_owned(), value));
    }
}

fn human_size(bytes: i64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} bytes") } else { format!("{value:.2} {}", UNITS[unit]) }
}

fn bitrate(bits_per_second: f64) -> String {
    if bits_per_second >= 1_000_000.0 {
        format!("{:.1} Mb/s", bits_per_second / 1_000_000.0)
    } else {
        format!("{:.0} kb/s", bits_per_second / 1000.0)
    }
}

/// Trim a number to at most `decimals` places without trailing zeros.
fn trim_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

fn aspect_name(aspect: f64) -> String {
    const KNOWN: [(f64, &str); 7] = [
        (16.0 / 9.0, "16:9"),
        (4.0 / 3.0, "4:3"),
        (21.0 / 9.0, "21:9"),
        (2.35, "2.35:1"),
        (2.39, "2.39:1"),
        (1.85, "1.85:1"),
        (1.0, "1:1"),
    ];
    KNOWN
        .iter()
        .find(|(ratio, _)| (ratio - aspect).abs() < 0.01)
        .map_or_else(|| format!("{}:1", trim_number(aspect, 2)), |(_, name)| (*name).to_owned())
}

/// Bits per component from an FFmpeg/libmpv pixel format name.
fn bit_depth(format: &str) -> Option<u32> {
    let format = format.to_ascii_lowercase();
    match format.as_str() {
        "nv12" | "yuv420p" | "yuv422p" | "yuv444p" | "rgb24" | "bgr24" | "rgba" | "bgra" | "gray" => return Some(8),
        "p010" => return Some(10),
        "p016" => return Some(16),
        _ => {}
    }
    // Names such as yuv420p10, yuv420p10le or gbrp12.
    let digits: String = format
        .rsplit('p')
        .next()?
        .trim_end_matches("le")
        .trim_end_matches("be")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok().filter(|depth| (8..=16).contains(depth))
}

fn dynamic_range(gamma: &str) -> String {
    match gamma {
        "pq" => "HDR (PQ)".into(),
        "hlg" => "HDR (HLG)".into(),
        _ => "SDR".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_rates() {
        assert_eq!(human_size(512), "512 bytes");
        assert_eq!(human_size(1536), "1.50 KB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.00 GB");
        assert_eq!(bitrate(4_200_000.0), "4.2 Mb/s");
        assert_eq!(bitrate(192_000.0), "192 kb/s");
        assert_eq!(trim_number(23.976, 3), "23.976");
        assert_eq!(trim_number(25.0, 3), "25");
    }

    #[test]
    fn reads_bit_depth_from_pixel_formats() {
        assert_eq!(bit_depth("yuv420p10"), Some(10));
        assert_eq!(bit_depth("yuv420p10le"), Some(10));
        assert_eq!(bit_depth("yuv420p"), Some(8));
        assert_eq!(bit_depth("p010"), Some(10));
        assert_eq!(bit_depth("gbrp12"), Some(12));
    }

    #[test]
    fn names_common_aspect_ratios() {
        assert_eq!(aspect_name(1.7777), "16:9");
        assert_eq!(aspect_name(2.39), "2.39:1");
        assert_eq!(aspect_name(1.66), "1.66:1");
        assert_eq!(dynamic_range("pq"), "HDR (PQ)");
        assert_eq!(dynamic_range("bt.1886"), "SDR");
    }
}
