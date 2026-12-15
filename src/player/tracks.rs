//! Audio, video and subtitle tracks and chapters, parsed from libmpv's
//! `track-list` and `chapter-list` properties, plus human-readable labels.

use super::node::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

impl TrackKind {
    fn parse(text: &str) -> Option<TrackKind> {
        match text {
            "video" => Some(TrackKind::Video),
            "audio" => Some(TrackKind::Audio),
            "sub" => Some(TrackKind::Subtitle),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub id: i64,
    pub kind: Option<TrackKind>,
    pub title: Option<String>,
    pub language: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    pub default: bool,
    pub forced: bool,
    pub external: bool,
    pub external_filename: Option<String>,
    /// An attached picture such as album art, not real video.
    pub image: bool,
    pub hearing_impaired: bool,
    pub channels: Option<i64>,
    pub sample_rate: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<f64>,
}

impl Track {
    pub fn from_node(node: &Node) -> Option<Track> {
        let non_empty =
            |key: &str| node.str_field(key).map(str::trim).filter(|text| !text.is_empty()).map(String::from);
        let flag = |key: &str| node.bool_field(key).unwrap_or(false);
        Some(Track {
            id: node.i64_field("id")?,
            kind: Some(TrackKind::parse(node.str_field("type")?)?),
            title: non_empty("title"),
            language: non_empty("lang"),
            codec: non_empty("codec"),
            selected: flag("selected"),
            default: flag("default"),
            forced: flag("forced"),
            external: flag("external"),
            external_filename: non_empty("external-filename"),
            image: flag("image") || flag("albumart"),
            hearing_impaired: flag("hearing-impaired"),
            channels: node.i64_field("demux-channel-count").or_else(|| node.i64_field("audio-channels")),
            sample_rate: node.i64_field("demux-samplerate"),
            width: node.i64_field("demux-w"),
            height: node.i64_field("demux-h"),
            fps: node.f64_field("demux-fps"),
        })
    }

    pub fn is(&self, kind: TrackKind) -> bool {
        self.kind == Some(kind)
    }

    /// The main name of the track, for example "English" or
    /// "Commentary (English)". Falls back to "Track N".
    pub fn label(&self) -> String {
        let language =
            self.language.as_deref().map(|code| language_name(code).map_or_else(|| code.to_owned(), String::from));
        let title = self.title.as_deref().filter(|title| !self.title_is_noise(title));
        match (title, language) {
            (Some(title), Some(language)) if !title.to_lowercase().contains(&language.to_lowercase()) => {
                format!("{title} ({language})")
            }
            (Some(title), _) => title.to_owned(),
            (None, Some(language)) => language,
            (None, None) => match (&self.external_filename, self.external) {
                (Some(path), true) => file_name(path).to_owned(),
                _ => format!("Track {}", self.id),
            },
        }
    }

    /// Secondary details: codec, channel layout and flags.
    pub fn detail(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(codec) = &self.codec {
            parts.push(codec_name(codec));
        }
        if self.is(TrackKind::Audio)
            && let Some(channels) = self.channels
        {
            parts.push(channel_layout_name(channels));
        }
        if self.is(TrackKind::Video)
            && let (Some(width), Some(height)) = (self.width, self.height)
        {
            parts.push(format!("{width}×{height}"));
        }
        if self.forced {
            parts.push("Forced".into());
        }
        if self.hearing_impaired {
            parts.push("SDH".into());
        }
        if self.external {
            parts.push("External".into());
        }
        parts.join(" · ")
    }

    /// Titles that only repeat technical details are not worth showing.
    fn title_is_noise(&self, title: &str) -> bool {
        let lower = title.to_lowercase();
        self.codec.as_deref().is_some_and(|codec| lower == codec.to_lowercase())
    }
}

pub fn parse_track_list(node: &Node) -> Vec<Track> {
    node.as_array().iter().filter_map(Track::from_node).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}

pub fn parse_chapter_list(node: &Node) -> Vec<Chapter> {
    node.as_array()
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let start = item.f64_field("time")?;
            let title = item
                .str_field("title")
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .map_or_else(|| format!("Chapter {}", index + 1), String::from);
            Some(Chapter { title, start })
        })
        .collect()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// English name of an ISO 639-1/639-2 language code, if known. Accepts
/// region suffixes such as `en-US`.
pub fn language_name(code: &str) -> Option<&'static str> {
    let primary = code.split(['-', '_']).next().unwrap_or(code).to_ascii_lowercase();
    let name = match primary.as_str() {
        "en" | "eng" => "English",
        "si" | "sin" => "Sinhala",
        "ta" | "tam" => "Tamil",
        "ja" | "jpn" => "Japanese",
        "es" | "spa" => "Spanish",
        "fr" | "fre" | "fra" => "French",
        "de" | "ger" | "deu" => "German",
        "it" | "ita" => "Italian",
        "pt" | "por" => "Portuguese",
        "ru" | "rus" => "Russian",
        "zh" | "chi" | "zho" => "Chinese",
        "ko" | "kor" => "Korean",
        "hi" | "hin" => "Hindi",
        "ar" | "ara" => "Arabic",
        "tr" | "tur" => "Turkish",
        "pl" | "pol" => "Polish",
        "nl" | "dut" | "nld" => "Dutch",
        "sv" | "swe" => "Swedish",
        "no" | "nor" | "nb" | "nob" | "nn" | "nno" => "Norwegian",
        "da" | "dan" => "Danish",
        "fi" | "fin" => "Finnish",
        "el" | "gre" | "ell" => "Greek",
        "he" | "heb" => "Hebrew",
        "th" | "tha" => "Thai",
        "vi" | "vie" => "Vietnamese",
        "id" | "ind" => "Indonesian",
        "ms" | "may" | "msa" => "Malay",
        "uk" | "ukr" => "Ukrainian",
        "cs" | "cze" | "ces" => "Czech",
        "sk" | "slo" | "slk" => "Slovak",
        "hu" | "hun" => "Hungarian",
        "ro" | "rum" | "ron" => "Romanian",
        "bg" | "bul" => "Bulgarian",
        "hr" | "hrv" => "Croatian",
        "sr" | "srp" => "Serbian",
        "sl" | "slv" => "Slovenian",
        "bn" | "ben" => "Bengali",
        "te" | "tel" => "Telugu",
        "ml" | "mal" => "Malayalam",
        "kn" | "kan" => "Kannada",
        "mr" | "mar" => "Marathi",
        "gu" | "guj" => "Gujarati",
        "pa" | "pan" => "Punjabi",
        "ur" | "urd" => "Urdu",
        "fa" | "per" | "fas" => "Persian",
        "tl" | "tgl" | "fil" => "Filipino",
        "ca" | "cat" => "Catalan",
        "eu" | "baq" | "eus" => "Basque",
        "gl" | "glg" => "Galician",
        "is" | "ice" | "isl" => "Icelandic",
        "lv" | "lav" => "Latvian",
        "lt" | "lit" => "Lithuanian",
        "et" | "est" => "Estonian",
        "ne" | "nep" => "Nepali",
        "my" | "bur" | "mya" => "Burmese",
        "km" | "khm" => "Khmer",
        "sw" | "swa" => "Swahili",
        "la" | "lat" => "Latin",
        "zxx" => "No linguistic content",
        "und" | "mis" | "mul" => return None,
        _ => return None,
    };
    Some(name)
}

/// Friendly codec names for the codec identifiers libmpv reports.
pub fn codec_name(codec: &str) -> String {
    let known = match codec.to_ascii_lowercase().as_str() {
        "h264" => "H.264",
        "hevc" | "h265" => "HEVC",
        "av1" => "AV1",
        "vp8" => "VP8",
        "vp9" => "VP9",
        "mpeg1video" => "MPEG-1",
        "mpeg2video" => "MPEG-2",
        "mpeg4" => "MPEG-4",
        "msmpeg4v3" => "DivX 3",
        "vc1" => "VC-1",
        "wmv3" => "WMV 9",
        "theora" => "Theora",
        "prores" => "ProRes",
        "mjpeg" => "Motion JPEG",
        "png" => "PNG",
        "aac" => "AAC",
        "ac3" => "Dolby Digital",
        "eac3" => "Dolby Digital Plus",
        "truehd" => "Dolby TrueHD",
        "dts" => "DTS",
        "flac" => "FLAC",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "mp3" => "MP3",
        "mp2" => "MP2",
        "alac" => "ALAC",
        "wmav2" | "wmapro" => "WMA",
        "subrip" | "srt" => "SRT",
        "ass" | "ssa" => "ASS",
        "webvtt" => "WebVTT",
        "mov_text" => "Timed Text",
        "hdmv_pgs_subtitle" => "PGS",
        "dvd_subtitle" => "VobSub",
        "dvb_subtitle" => "DVB",
        "microdvd" => "MicroDVD",
        _ => {
            if let Some(pcm) = codec.strip_prefix("pcm_") {
                return format!("PCM {}", pcm.to_uppercase());
            }
            return codec.to_uppercase();
        }
    };
    known.to_owned()
}

pub fn channel_layout_name(channels: i64) -> String {
    match channels {
        1 => "Mono".into(),
        2 => "Stereo".into(),
        3 => "2.1".into(),
        6 => "5.1".into(),
        7 => "6.1".into(),
        8 => "7.1".into(),
        other => format!("{other} channels"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(fields: &[(&str, Node)]) -> Node {
        Node::map(fields.iter().cloned())
    }

    #[test]
    fn parses_tracks_and_skips_invalid_entries() {
        let list = Node::Array(vec![
            track(&[
                ("id", 1.into()),
                ("type", "audio".into()),
                ("lang", "jpn".into()),
                ("codec", "ac3".into()),
                ("demux-channel-count", 6.into()),
                ("selected", true.into()),
            ]),
            track(&[
                ("id", 2.into()),
                ("type", "sub".into()),
                ("title", "Signs & Songs".into()),
                ("forced", true.into()),
            ]),
            track(&[("type", "audio".into())]),
            track(&[("id", 3.into()), ("type", "data".into())]),
        ]);
        let tracks = parse_track_list(&list);
        assert_eq!(tracks.len(), 2);
        assert!(tracks[0].is(TrackKind::Audio) && tracks[0].selected);
        assert_eq!(tracks[0].label(), "Japanese");
        assert_eq!(tracks[0].detail(), "Dolby Digital · 5.1");
        assert_eq!(tracks[1].label(), "Signs & Songs");
        assert_eq!(tracks[1].detail(), "Forced");
    }

    #[test]
    fn labels_combine_title_and_language() {
        let mut track = Track { id: 4, kind: Some(TrackKind::Audio), ..Track::default() };
        assert_eq!(track.label(), "Track 4");
        track.language = Some("en-US".into());
        assert_eq!(track.label(), "English");
        track.title = Some("Commentary".into());
        assert_eq!(track.label(), "Commentary (English)");
        track.title = Some("English Stereo".into());
        assert_eq!(track.label(), "English Stereo");
        track.language = Some("xyz".into());
        track.title = None;
        assert_eq!(track.label(), "xyz");
    }

    #[test]
    fn external_tracks_fall_back_to_file_name() {
        let track = Track {
            id: 7,
            kind: Some(TrackKind::Subtitle),
            external: true,
            external_filename: Some("/films/subs/Movie.si.srt".into()),
            codec: Some("subrip".into()),
            ..Track::default()
        };
        assert_eq!(track.label(), "Movie.si.srt");
        assert_eq!(track.detail(), "SRT · External");
    }

    #[test]
    fn parses_chapters_with_fallback_titles() {
        let list = Node::Array(vec![
            track(&[("title", "Opening".into()), ("time", 0.0.into())]),
            track(&[("time", 600.5.into())]),
            track(&[("title", "No time".into())]),
        ]);
        let chapters = parse_chapter_list(&list);
        assert_eq!(
            chapters,
            vec![Chapter { title: "Opening".into(), start: 0.0 }, Chapter { title: "Chapter 2".into(), start: 600.5 },]
        );
    }

    #[test]
    fn names_languages_codecs_and_layouts() {
        assert_eq!(language_name("sin"), Some("Sinhala"));
        assert_eq!(language_name("TA"), Some("Tamil"));
        assert_eq!(language_name("und"), None);
        assert_eq!(codec_name("hevc"), "HEVC");
        assert_eq!(codec_name("pcm_s16le"), "PCM S16LE");
        assert_eq!(codec_name("weird"), "WEIRD");
        assert_eq!(channel_layout_name(8), "7.1");
        assert_eq!(channel_layout_name(4), "4 channels");
    }
}
