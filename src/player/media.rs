//! Media sources: local files and network URLs, with the validation that
//! keeps untrusted input (command line, drag and drop, other instances)
//! from reaching libmpv as anything but a plain file or a known protocol.

use std::path::{Path, PathBuf};

use crate::utils::natural::natural_cmp;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "3g2", "3gp", "asf", "avi", "divx", "dv", "f4v", "flv", "h264", "h265", "hevc", "ivf", "m2t", "m2ts", "m2v", "m4v",
    "mkv", "mk3d", "mov", "mp4", "mpe", "mpeg", "mpg", "mts", "mxf", "nut", "ogm", "ogv", "qt", "rm", "rmvb", "ts",
    "vob", "webm", "wmv", "y4m",
];

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "ac3", "aif", "aifc", "aiff", "alac", "amr", "ape", "au", "caf", "dff", "dsf", "dts", "eac3", "flac", "m4a",
    "m4b", "mka", "mp2", "mp3", "mpc", "oga", "ogg", "opus", "spx", "tta", "wav", "weba", "wma", "wv",
];

pub const SUBTITLE_EXTENSIONS: &[&str] =
    &["ass", "idx", "jss", "lrc", "mks", "rt", "sami", "smi", "srt", "ssa", "sub", "sup", "ttml", "usf", "vtt"];

pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8"];

/// Network protocols that may be opened. Everything else (including mpv's
/// special protocols such as `edl://`, `fd://` or `lavf://`) is refused.
pub const URL_SCHEMES: &[&str] =
    &["http", "https", "rtsp", "rtsps", "rtmp", "rtmps", "rtp", "srt", "udp", "mms", "mmsh", "ftp"];

/// The file types Irys offers to open, as announced to the desktop.
#[cfg(any(target_os = "linux", test))]
pub const MIME_TYPES: &[&str] = &[
    "video/3gpp",
    "video/3gpp2",
    "video/dv",
    "video/mp2t",
    "video/mp4",
    "video/mpeg",
    "video/ogg",
    "video/quicktime",
    "video/webm",
    "video/x-flv",
    "video/x-m4v",
    "video/x-matroska",
    "video/x-matroska-3d",
    "video/x-ms-asf",
    "video/x-ms-wmv",
    "video/x-msvideo",
    "video/x-ogm+ogg",
    "video/x-theora+ogg",
    "application/mxf",
    "application/vnd.rn-realmedia",
    "audio/aac",
    "audio/ac3",
    "audio/amr",
    "audio/flac",
    "audio/mp4",
    "audio/mpeg",
    "audio/ogg",
    "audio/vnd.dts",
    "audio/webm",
    "audio/x-aiff",
    "audio/x-ape",
    "audio/x-caf",
    "audio/x-flac",
    "audio/x-m4a",
    "audio/x-matroska",
    "audio/x-ms-wma",
    "audio/x-musepack",
    "audio/x-opus+ogg",
    "audio/x-tta",
    "audio/x-vorbis+ogg",
    "audio/x-wav",
    "audio/x-wavpack",
    "audio/x-mpegurl",
    "application/vnd.apple.mpegurl",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Subtitle,
    Playlist,
}

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let extension = extension.as_str();
    if VIDEO_EXTENSIONS.contains(&extension) {
        Some(MediaKind::Video)
    } else if AUDIO_EXTENSIONS.contains(&extension) {
        Some(MediaKind::Audio)
    } else if SUBTITLE_EXTENSIONS.contains(&extension) {
        Some(MediaKind::Subtitle)
    } else if PLAYLIST_EXTENSIONS.contains(&extension) {
        Some(MediaKind::Playlist)
    } else {
        None
    }
}

/// Audio or video, judged by the file extension.
pub fn is_playable(path: &Path) -> bool {
    matches!(kind_of(path), Some(MediaKind::Video | MediaKind::Audio))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    File(PathBuf),
    Url(String),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SourceError {
    #[error("nothing to open")]
    Empty,
    #[error("the address uses an unsupported protocol ({0})")]
    UnsupportedScheme(String),
    #[error("the address is not valid")]
    InvalidUrl,
}

impl Source {
    /// Interpret text typed or passed by the user: a URL with an allowed
    /// scheme, a `file://` URL, or a file path (made absolute).
    pub fn parse(input: &str) -> Result<Source, SourceError> {
        let input = input.trim();
        if input.is_empty() {
            return Err(SourceError::Empty);
        }
        // An existing file wins, even if its name looks like `name:rest`.
        if Path::new(input).exists() {
            return Ok(Source::from_path(PathBuf::from(input)));
        }
        if let Some((scheme, rest)) = split_scheme(input) {
            let scheme = scheme.to_ascii_lowercase();
            if scheme == "file" {
                return file_url_to_path(rest).map(Source::from_path).ok_or(SourceError::InvalidUrl);
            }
            if !URL_SCHEMES.contains(&scheme.as_str()) {
                return Err(SourceError::UnsupportedScheme(scheme));
            }
            let host_and_path = rest.strip_prefix("//").ok_or(SourceError::InvalidUrl)?;
            if host_and_path.is_empty() || input.chars().any(char::is_control) || input.contains(char::is_whitespace) {
                return Err(SourceError::InvalidUrl);
            }
            return Ok(Source::Url(input.to_owned()));
        }
        Ok(Source::from_path(PathBuf::from(input)))
    }

    /// A local file. Relative paths are resolved against the current
    /// directory so libmpv never sees something that looks like a protocol.
    pub fn from_path(path: PathBuf) -> Source {
        let absolute =
            if path.is_absolute() { path } else { std::env::current_dir().map(|dir| dir.join(&path)).unwrap_or(path) };
        Source::File(absolute)
    }

    /// The string handed to libmpv's `loadfile`.
    pub fn target(&self) -> String {
        match self {
            Source::File(path) => path.to_string_lossy().into_owned(),
            Source::Url(url) => url.clone(),
        }
    }

    /// A short name for lists and the title bar.
    pub fn display_name(&self) -> String {
        match self {
            Source::File(path) => path
                .file_stem()
                .or_else(|| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            Source::Url(url) => {
                let without_query = url.split(['?', '#']).next().unwrap_or(url);
                let last = without_query.trim_end_matches('/').rsplit('/').next().unwrap_or(without_query);
                let decoded = percent_decode(last);
                if decoded.is_empty() || without_query.trim_end_matches('/').ends_with(&format!("//{last}")) {
                    redact_url(url)
                } else {
                    decoded
                }
            }
        }
    }

    /// A URI for other applications such as the desktop's media controls:
    /// `file://` for local files, the URL without credentials or query
    /// otherwise.
    pub fn uri(&self) -> String {
        match self {
            Source::File(path) => file_uri(path),
            Source::Url(url) => redact_url(url),
        }
    }

    /// Text safe to write to logs: URLs lose credentials and queries.
    pub fn redacted(&self) -> String {
        match self {
            Source::File(path) => path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            Source::Url(url) => redact_url(url),
        }
    }
}

fn split_scheme(input: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = input.split_once(':')?;
    // A single letter is a Windows drive (`C:\...`), not a scheme.
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then_some((scheme, rest))
}

/// The `file://` URI of an absolute path. Everything but unreserved
/// characters and separators is percent-encoded, byte by byte.
fn file_uri(path: &Path) -> String {
    use std::fmt::Write;
    let bytes = path_bytes(path);
    let mut uri = String::with_capacity(bytes.len() + 8);
    uri.push_str("file://");
    if bytes.first() != Some(&b'/') {
        uri.push('/');
    }
    for &byte in bytes.iter() {
        if byte.is_ascii_alphanumeric() || b"-._~/:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The bytes of a path: exact on Unix, UTF-8 with `/` separators on Windows.
#[cfg(unix)]
fn path_bytes(path: &Path) -> std::borrow::Cow<'_, [u8]> {
    use std::os::unix::ffi::OsStrExt;
    std::borrow::Cow::Borrowed(path.as_os_str().as_bytes())
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> std::borrow::Cow<'_, [u8]> {
    std::borrow::Cow::Owned(path.to_string_lossy().replace('\\', "/").into_bytes())
}

/// `file:///home/a%20b.mkv` → `/home/a b.mkv`; `file:///C:/x.mkv` → `C:/x.mkv`.
fn file_url_to_path(rest: &str) -> Option<PathBuf> {
    let path = rest.strip_prefix("//")?;
    // Skip an optional host ("localhost" or empty).
    let path = match path.find('/') {
        Some(0) => path,
        Some(index) if path[..index].eq_ignore_ascii_case("localhost") => &path[index..],
        _ => return None,
    };
    let decoded = percent_decode(path);
    let bytes = decoded.as_bytes();
    let windows_drive = bytes.len() > 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    Some(PathBuf::from(if windows_drive { &decoded[1..] } else { &decoded }))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%' && index + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[index + 1..index + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(value) = escaped {
            out.push(value);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Remove credentials, query and fragment from a URL for display and logs.
pub fn redact_url(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    match without_query.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = rest.split_once('/').map_or((rest, ""), |(authority, path)| (authority, path));
            let host = authority.rsplit('@').next().unwrap_or(authority);
            if path.is_empty() { format!("{scheme}://{host}") } else { format!("{scheme}://{host}/{path}") }
        }
        None => without_query.to_owned(),
    }
}

/// `text` with every URL in it passed through [`redact_url`]. libmpv's log
/// messages quote the addresses being opened, credentials and all.
pub fn redact_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(separator) = rest.find("://") {
        // The scheme: ASCII letters, digits, `+`, `-` and `.`, starting with
        // a letter. Stepping back over ASCII bytes only keeps `start` on a
        // character boundary.
        let bytes = rest.as_bytes();
        let mut start = separator;
        while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || b"+-.".contains(&bytes[start - 1])) {
            start -= 1;
        }
        while start < separator && !bytes[start].is_ascii_alphabetic() {
            start += 1;
        }
        let after = separator + "://".len();
        if start == separator {
            out.push_str(&rest[..after]);
            rest = &rest[after..];
            continue;
        }
        let end = rest[after..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
            .map_or(rest.len(), |length| after + length);
        out.push_str(&rest[..start]);
        out.push_str(&redact_url(&rest[start..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Playable files directly inside `dir` (and, with `recursive`, in its
/// subfolders, up to a few levels deep), in natural order. At most `limit`
/// files are returned.
pub fn scan_folder(dir: &Path, recursive: bool, limit: usize) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect(dir, if recursive { 4 } else { 0 }, limit, &mut files)?;
    files.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    Ok(files)
}

fn collect(dir: &Path, depth: usize, limit: usize, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut subdirs = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else { continue };
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        if file_type.is_dir() {
            if depth > 0 && !hidden {
                subdirs.push(path);
            }
        } else if is_playable(&path) && !hidden {
            if files.len() >= limit {
                return Ok(());
            }
            files.push(path);
        }
    }
    subdirs.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    for subdir in subdirs {
        if files.len() >= limit {
            break;
        }
        // Unreadable subfolders are skipped rather than failing the scan.
        let _ = collect(&subdir, depth - 1, limit, files);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/x` as an absolute path on this system: unchanged on Unix, on drive
    /// `C:` on Windows, where `/x` alone is relative to the current drive.
    fn absolute(path: &str) -> PathBuf {
        PathBuf::from(if cfg!(windows) { format!("C:{path}") } else { path.to_owned() })
    }

    /// The `file://` URL of `absolute(path)`, with `host` before the path.
    fn file_url(host: &str, path: &str) -> String {
        format!("file://{host}{}{path}", if cfg!(windows) { "/C:" } else { "" })
    }

    #[test]
    fn makes_file_uris_that_read_back() {
        let source = Source::File(absolute("/films/My Film (2019) #1.mkv"));
        assert_eq!(source.uri(), file_url("", "/films/My%20Film%20%282019%29%20%231.mkv"));
        for path in ["/films/My Film (2019) #1.mkv", "/music/සිංහල ගීත/100%.flac", "/a/b"] {
            let uri = Source::File(absolute(path)).uri();
            assert_eq!(Source::parse(&uri), Ok(Source::File(absolute(path))), "{uri}");
        }
        let url = Source::Url("https://user:secret@example.com/live.m3u8?token=abc".into());
        assert!(!url.uri().contains("secret") && !url.uri().contains("token"));
    }

    #[test]
    fn classifies_extensions_case_insensitively() {
        assert_eq!(kind_of(Path::new("a/Movie.MKV")), Some(MediaKind::Video));
        assert_eq!(kind_of(Path::new("song.flac")), Some(MediaKind::Audio));
        assert_eq!(kind_of(Path::new("movie.si.srt")), Some(MediaKind::Subtitle));
        assert_eq!(kind_of(Path::new("list.m3u8")), Some(MediaKind::Playlist));
        assert_eq!(kind_of(Path::new("notes.txt")), None);
        assert_eq!(kind_of(Path::new("noextension")), None);
        assert!(is_playable(Path::new("x.webm")));
        assert!(!is_playable(Path::new("x.srt")));
    }

    #[test]
    fn accepts_network_urls_and_refuses_special_protocols() {
        assert_eq!(
            Source::parse(" https://example.com/video.mp4 "),
            Ok(Source::Url("https://example.com/video.mp4".into()))
        );
        assert!(matches!(Source::parse("RTSP://camera.local/stream"), Ok(Source::Url(_))));
        assert_eq!(Source::parse("edl://x"), Err(SourceError::UnsupportedScheme("edl".into())));
        assert_eq!(Source::parse("lavf://x"), Err(SourceError::UnsupportedScheme("lavf".into())));
        assert_eq!(Source::parse("javascript:alert(1)"), Err(SourceError::UnsupportedScheme("javascript".into())));
        assert_eq!(Source::parse("http:/broken"), Err(SourceError::InvalidUrl));
        assert_eq!(Source::parse("http://has space/x"), Err(SourceError::InvalidUrl));
        assert_eq!(Source::parse("   "), Err(SourceError::Empty));
    }

    #[test]
    fn makes_paths_absolute_and_decodes_file_urls() {
        let Source::File(path) = Source::parse("relative/movie.mkv").unwrap() else { panic!() };
        assert!(path.is_absolute() && path.ends_with("relative/movie.mkv"));
        assert_eq!(
            Source::parse(&file_url("", "/home/me/My%20Film.mkv")),
            Ok(Source::File(absolute("/home/me/My Film.mkv")))
        );
        assert_eq!(Source::parse(&file_url("localhost", "/tmp/a.mp4")), Ok(Source::File(absolute("/tmp/a.mp4"))));
        assert_eq!(file_url_to_path("///C:/Videos/a.mp4"), Some(PathBuf::from("C:/Videos/a.mp4")));
        assert_eq!(Source::parse("file://remote-host/a.mp4"), Err(SourceError::InvalidUrl));
        assert!(matches!(Source::parse(r"C:\Videos\film.mkv"), Ok(Source::File(_))));
    }

    #[test]
    fn redacts_every_url_in_a_message() {
        assert_eq!(
            redact_urls("Failed to open https://user:secret@example.com/live.m3u8?token=abc."),
            "Failed to open https://example.com/live.m3u8"
        );
        assert_eq!(
            redact_urls("[ffmpeg] \"rtsp://admin:pw@cam.local/stream\" or udp://239.0.0.1:1234?pkt_size=1316 failed"),
            "[ffmpeg] \"rtsp://cam.local/stream\" or udp://239.0.0.1:1234 failed"
        );
        assert_eq!(redact_urls("සිංහල https://a.example/x#t=5 ok"), "සිංහල https://a.example/x ok");
        assert_eq!(redact_urls("file:///films/a%20b.mkv"), "file:///films/a%20b.mkv");
        assert_eq!(redact_urls("odd :// text, 1://x and ://"), "odd :// text, 1://x and ://");
        assert_eq!(redact_urls("no address here"), "no address here");
    }

    #[test]
    fn names_and_redacts_sources() {
        assert_eq!(Source::File("/films/The Film (2020).mkv".into()).display_name(), "The Film (2020)");
        assert_eq!(
            Source::Url("https://cdn.example.com/media/My%20Clip.mp4?token=1".into()).display_name(),
            "My Clip.mp4"
        );
        assert_eq!(Source::Url("https://user:secret@example.com/?q=1".into()).display_name(), "https://example.com");
        assert_eq!(redact_url("https://user:pw@host:8080/a/b?token=x#t"), "https://host:8080/a/b");
        assert_eq!(Source::Url("rtsp://admin:pw@cam/live".into()).redacted(), "rtsp://cam/live");
    }

    #[test]
    fn scans_folders_in_natural_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Episode 10.mkv", "Episode 2.mkv", "notes.txt", ".hidden.mkv", "Episode 1.MP4"] {
            std::fs::write(dir.path().join(name), b"").unwrap();
        }
        std::fs::create_dir(dir.path().join("Extras")).unwrap();
        std::fs::write(dir.path().join("Extras").join("Trailer.webm"), b"").unwrap();

        let names = |files: Vec<PathBuf>| -> Vec<String> {
            files.iter().map(|file| file.file_name().unwrap().to_string_lossy().into_owned()).collect()
        };
        assert_eq!(
            names(scan_folder(dir.path(), false, 100).unwrap()),
            ["Episode 1.MP4", "Episode 2.mkv", "Episode 10.mkv"]
        );
        assert_eq!(names(scan_folder(dir.path(), true, 100).unwrap()).len(), 4);
        assert_eq!(names(scan_folder(dir.path(), true, 2).unwrap()).len(), 2);
    }
}
