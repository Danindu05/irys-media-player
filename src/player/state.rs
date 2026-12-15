//! The authoritative playback state, owned by the UI thread and updated only
//! from engine events.

use super::events::{Observed, PlayerEvent};
use super::mpv::EndReason;
use super::node::Node;
use super::tracks::{Chapter, Track, TrackKind, parse_chapter_list, parse_track_list};

/// Seconds into a file or chapter after which "previous" restarts it
/// instead of going back to the one before.
pub const RESTART_AFTER: f64 = 3.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackState {
    /// No file is loaded (libmpv is idle).
    pub idle: bool,
    /// A file was requested and is still opening.
    pub loading: bool,
    pub paused: bool,
    pub ended: bool,
    pub seeking: bool,
    /// Waiting for the network cache to fill, with the fill percentage.
    pub buffering: Option<i64>,
    pub position: f64,
    pub duration: Option<f64>,
    pub seekable: bool,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub title: String,
    pub path: Option<String>,
    pub tracks: Vec<Track>,
    pub chapters: Vec<Chapter>,
    pub chapter: Option<usize>,
    /// Display width and height of the video, 0 when unknown.
    pub video_dimensions: (i64, i64),
    /// Ranges (in seconds) the demuxer has cached.
    pub buffered: Vec<(f64, f64)>,
    pub hwdec: Option<String>,
    pub sub_delay: f64,
    pub audio_delay: f64,
    pub subtitles_visible: bool,
    pub rotation: i64,
    pub zoom: f64,
    pub aspect: String,
    pub audio_device: String,
    pub audio_devices: Vec<AudioDevice>,
    pub loop_file: bool,
    /// Why the last file failed to play.
    pub error: Option<String>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        PlaybackState {
            idle: true,
            loading: false,
            paused: false,
            ended: false,
            seeking: false,
            buffering: None,
            position: 0.0,
            duration: None,
            seekable: false,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            title: String::new(),
            path: None,
            tracks: Vec::new(),
            chapters: Vec::new(),
            chapter: None,
            video_dimensions: (0, 0),
            buffered: Vec::new(),
            hwdec: None,
            sub_delay: 0.0,
            audio_delay: 0.0,
            subtitles_visible: true,
            rotation: 0,
            zoom: 0.0,
            aspect: "-1".into(),
            audio_device: "auto".into(),
            audio_devices: Vec::new(),
            loop_file: false,
            error: None,
        }
    }
}

/// Which parts of the state an event changed, so the UI only rebuilds lists
/// when needed. Scalar values are cheap to push every time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Changes {
    pub tracks: bool,
    pub chapters: bool,
    pub buffered: bool,
    pub devices: bool,
    pub media: bool,
}

impl Changes {
    /// Everything changed: used to fill the UI the first time.
    pub fn all() -> Changes {
        Changes { tracks: true, chapters: true, buffered: true, devices: true, media: true }
    }

    pub fn merge(&mut self, other: Changes) {
        self.tracks |= other.tracks;
        self.chapters |= other.chapters;
        self.buffered |= other.buffered;
        self.devices |= other.devices;
        self.media |= other.media;
    }
}

impl PlaybackState {
    /// Whether the player view should be shown.
    pub fn has_media(&self) -> bool {
        !self.idle || self.loading
    }

    /// Whether a video is playing, rather than paused, ended or showing a
    /// song's cover: the screen should stay on then.
    pub fn video_playing(&self) -> bool {
        self.has_media()
            && !self.paused
            && !self.ended
            && self.selected(TrackKind::Video).is_some_and(|track| !track.image)
    }

    pub fn tracks_of(&self, kind: TrackKind) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |track| track.is(kind))
    }

    pub fn selected(&self, kind: TrackKind) -> Option<&Track> {
        self.tracks_of(kind).find(|track| track.selected)
    }

    /// The displayed video size once both dimensions are known.
    pub fn video_size(&self) -> Option<(i64, i64)> {
        let (width, height) = self.video_dimensions;
        (width > 0 && height > 0).then_some((width, height))
    }

    /// The chapter that contains `position`, if chapters exist.
    pub fn chapter_at(&self, position: f64) -> Option<usize> {
        self.chapters.iter().rposition(|chapter| chapter.start <= position + 0.001)
    }

    /// The chapter "next" or "previous" goes to, or `None` when they should
    /// move to another file instead. Going back restarts the current chapter
    /// once a few seconds into it, like a disc player.
    pub fn chapter_step(&self, forward: bool) -> Option<usize> {
        if !self.seekable || self.chapters.is_empty() {
            return None;
        }
        let current = self.chapter_at(self.position);
        if forward {
            let next = current.map_or(0, |index| index + 1);
            (next < self.chapters.len()).then_some(next)
        } else {
            let index = current?;
            if self.position - self.chapters[index].start > RESTART_AFTER { Some(index) } else { index.checked_sub(1) }
        }
    }

    pub fn apply(&mut self, event: &PlayerEvent) -> Changes {
        let mut changes = Changes::default();
        match event {
            PlayerEvent::FileStarted => {
                self.loading = true;
                self.ended = false;
                self.error = None;
                self.position = 0.0;
                self.duration = None;
                // The previous file's; libmpv reports this one's shortly.
                self.title.clear();
                self.buffered.clear();
                changes.media = true;
                changes.buffered = true;
            }
            PlayerEvent::FileLoaded => {
                self.loading = false;
                changes.media = true;
            }
            PlayerEvent::FileEnded { reason, error } => {
                self.loading = false;
                if *reason == EndReason::Error {
                    self.error = Some(error.clone().unwrap_or_else(|| "unknown error".into()));
                }
                changes.media = true;
            }
            PlayerEvent::Restarted => self.seeking = false,
            PlayerEvent::Property(observed, value) => self.apply_property(*observed, value, &mut changes),
            PlayerEvent::CommandReply { .. } | PlayerEvent::Shutdown => {}
        }
        changes
    }

    fn apply_property(&mut self, observed: Observed, value: &Node, changes: &mut Changes) {
        let flag = value.as_bool().unwrap_or(false);
        match observed {
            Observed::Pause => self.paused = flag,
            Observed::IdleActive => {
                self.idle = flag;
                if flag {
                    self.reset_media();
                    changes.tracks = true;
                    changes.chapters = true;
                    changes.buffered = true;
                }
                changes.media = true;
            }
            Observed::EofReached => self.ended = flag,
            Observed::Seeking => self.seeking = flag,
            Observed::PausedForCache => {
                self.buffering = if flag { Some(self.buffering.unwrap_or(0)) } else { None };
            }
            Observed::CacheBufferingState => {
                if let (Some(percent), Some(_)) = (value.as_i64(), self.buffering) {
                    self.buffering = Some(percent.clamp(0, 100));
                }
            }
            Observed::TimePos => {
                if let Some(position) = value.as_f64() {
                    self.position = position.max(0.0);
                    let chapter = self.chapter_at(self.position);
                    if chapter != self.chapter {
                        self.chapter = chapter;
                    }
                }
            }
            Observed::Duration => {
                self.duration = value.as_f64().filter(|duration| duration.is_finite() && *duration > 0.0)
            }
            Observed::Seekable => self.seekable = flag,
            Observed::Volume => self.volume = value.as_f64().unwrap_or(self.volume),
            Observed::Mute => self.muted = flag,
            Observed::Speed => self.speed = value.as_f64().unwrap_or(1.0),
            Observed::MediaTitle => {
                self.title = value.as_str().unwrap_or_default().to_owned();
                changes.media = true;
            }
            Observed::Path => {
                self.path = value.as_str().map(String::from);
                changes.media = true;
            }
            Observed::TrackList => {
                self.tracks = parse_track_list(value);
                changes.tracks = true;
            }
            Observed::ChapterList => {
                self.chapters = parse_chapter_list(value);
                self.chapter = self.chapter_at(self.position);
                changes.chapters = true;
            }
            Observed::Chapter => {
                self.chapter = value.as_i64().and_then(|index| usize::try_from(index).ok());
            }
            Observed::VideoWidth => {
                self.video_dimensions.0 = value.as_i64().unwrap_or(0);
                changes.media = true;
            }
            Observed::VideoHeight => {
                self.video_dimensions.1 = value.as_i64().unwrap_or(0);
                changes.media = true;
            }
            Observed::DemuxerCacheState => {
                self.buffered = value
                    .get("seekable-ranges")
                    .map(|ranges| {
                        ranges
                            .as_array()
                            .iter()
                            .filter_map(|range| Some((range.f64_field("start")?, range.f64_field("end")?)))
                            .filter(|(start, end)| end > start)
                            .collect()
                    })
                    .unwrap_or_default();
                changes.buffered = true;
            }
            Observed::HwdecCurrent => {
                self.hwdec = value.as_str().filter(|name| !name.is_empty() && *name != "no").map(String::from);
            }
            Observed::SubDelay => self.sub_delay = value.as_f64().unwrap_or(0.0),
            Observed::AudioDelay => self.audio_delay = value.as_f64().unwrap_or(0.0),
            Observed::SubVisibility => self.subtitles_visible = flag,
            Observed::VideoRotate => self.rotation = value.as_i64().unwrap_or(0),
            Observed::VideoZoom => self.zoom = value.as_f64().unwrap_or(0.0),
            Observed::VideoAspectOverride => self.aspect = value.as_str().unwrap_or("-1").to_owned(),
            Observed::AudioDevice => {
                self.audio_device = value.as_str().unwrap_or("auto").to_owned();
                changes.devices = true;
            }
            Observed::AudioDeviceList => {
                self.audio_devices = value
                    .as_array()
                    .iter()
                    .filter_map(|device| {
                        Some(AudioDevice {
                            name: device.str_field("name")?.to_owned(),
                            description: device.str_field("description").unwrap_or_default().to_owned(),
                        })
                    })
                    .collect();
                changes.devices = true;
            }
            Observed::LoopFile => self.loop_file = value.as_str().is_some_and(|mode| mode != "no"),
        }
    }

    fn reset_media(&mut self) {
        self.loading = false;
        self.ended = false;
        self.seeking = false;
        self.buffering = None;
        self.position = 0.0;
        self.duration = None;
        self.seekable = false;
        self.title.clear();
        self.path = None;
        self.tracks.clear();
        self.chapters.clear();
        self.chapter = None;
        self.video_dimensions = (0, 0);
        self.buffered.clear();
        self.hwdec = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(observed: Observed, value: impl Into<Node>) -> PlayerEvent {
        PlayerEvent::Property(observed, value.into())
    }

    #[test]
    fn starts_idle_without_media() {
        let state = PlaybackState::default();
        assert!(state.idle && !state.has_media());
    }

    #[test]
    fn follows_a_file_from_loading_to_idle() {
        let mut state = PlaybackState::default();
        state.apply(&PlayerEvent::FileStarted);
        assert!(state.loading && state.has_media());
        state.apply(&property(Observed::IdleActive, false));
        state.apply(&PlayerEvent::FileLoaded);
        state.apply(&property(Observed::Duration, 120.0));
        state.apply(&property(Observed::TimePos, 30.0));
        state.apply(&property(Observed::MediaTitle, "Film"));
        assert!(!state.loading && state.has_media());
        assert_eq!(state.duration, Some(120.0));
        assert_eq!(state.title, "Film");

        state.apply(&PlayerEvent::FileStarted);
        assert!(state.title.is_empty() && state.duration.is_none());

        let changes = state.apply(&property(Observed::IdleActive, true));
        assert!(changes.tracks && changes.media);
        assert!(!state.has_media());
        assert_eq!(state.duration, None);
        assert!(state.title.is_empty());
    }

    #[test]
    fn records_load_errors() {
        let mut state = PlaybackState::default();
        state.apply(&PlayerEvent::FileStarted);
        state.apply(&PlayerEvent::FileEnded {
            reason: EndReason::Error,
            error: Some("unrecognized file format".into()),
        });
        assert!(!state.loading);
        assert_eq!(state.error.as_deref(), Some("unrecognized file format"));
        state.apply(&PlayerEvent::FileStarted);
        assert_eq!(state.error, None);
    }

    #[test]
    fn ignores_invalid_durations_and_negative_positions() {
        let mut state = PlaybackState::default();
        state.apply(&property(Observed::Duration, f64::NAN));
        assert_eq!(state.duration, None);
        state.apply(&property(Observed::Duration, 0.0));
        assert_eq!(state.duration, None);
        state.apply(&property(Observed::TimePos, -0.2));
        assert_eq!(state.position, 0.0);
    }

    #[test]
    fn tracks_chapters_and_selection() {
        let mut state = PlaybackState::default();
        let tracks = Node::Array(vec![
            Node::map([("id", 1.into()), ("type", "video".into()), ("selected", true.into())]),
            Node::map([("id", 1.into()), ("type", "audio".into()), ("lang", "eng".into()), ("selected", true.into())]),
            Node::map([("id", 2.into()), ("type", "audio".into()), ("lang", "jpn".into())]),
            Node::map([("id", 1.into()), ("type", "sub".into()), ("lang", "sin".into())]),
        ]);
        assert!(state.apply(&PlayerEvent::Property(Observed::TrackList, tracks)).tracks);
        assert!(state.selected(TrackKind::Video).is_some_and(|track| !track.image));
        assert_eq!(state.tracks_of(TrackKind::Audio).count(), 2);
        assert_eq!(state.selected(TrackKind::Audio).map(|track| track.label()), Some("English".into()));
        assert!(state.selected(TrackKind::Subtitle).is_none());

        let chapters = Node::Array(vec![
            Node::map([("title", "A".into()), ("time", 0.0.into())]),
            Node::map([("title", "B".into()), ("time", 10.0.into())]),
        ]);
        state.apply(&property(Observed::TimePos, 12.0));
        state.apply(&PlayerEvent::Property(Observed::ChapterList, chapters));
        assert_eq!(state.chapter, Some(1));
        state.apply(&property(Observed::TimePos, 3.0));
        assert_eq!(state.chapter, Some(0));
    }

    #[test]
    fn steps_between_chapters() {
        let mut state = PlaybackState { seekable: true, ..PlaybackState::default() };
        assert_eq!(state.chapter_step(true), None);
        state.chapters = [0.0, 10.0, 20.0]
            .iter()
            .enumerate()
            .map(|(index, &start)| Chapter { title: format!("Chapter {}", index + 1), start })
            .collect();

        state.position = 12.0;
        assert_eq!(state.chapter_step(true), Some(2));
        assert_eq!(state.chapter_step(false), Some(0), "just into a chapter goes to the one before");
        state.position = 15.0;
        assert_eq!(state.chapter_step(false), Some(1), "well into a chapter restarts it");
        state.position = 1.0;
        assert_eq!(state.chapter_step(false), None, "the first chapter leaves for the previous file");
        state.position = 25.0;
        assert_eq!(state.chapter_step(true), None, "the last chapter leaves for the next file");

        state.chapters[0].start = 5.0;
        state.position = 2.0;
        assert_eq!(state.chapter_step(true), Some(0));
        assert_eq!(state.chapter_step(false), None);
        state.seekable = false;
        assert_eq!(state.chapter_step(true), None);
    }

    #[test]
    fn keeps_the_screen_on_only_while_a_video_plays() {
        let video = |cover: bool| {
            Node::Array(vec![Node::map([
                ("id", 1.into()),
                ("type", "video".into()),
                ("albumart", cover.into()),
                ("selected", true.into()),
            ])])
        };
        let mut state = PlaybackState::default();
        state.apply(&property(Observed::TrackList, video(false)));
        assert!(!state.video_playing(), "nothing is loaded");
        state.apply(&property(Observed::IdleActive, false));
        assert!(state.video_playing());
        state.paused = true;
        assert!(!state.video_playing(), "paused");
        state.paused = false;
        state.ended = true;
        assert!(!state.video_playing(), "ended");
        state.ended = false;
        state.apply(&property(Observed::TrackList, video(true)));
        assert!(!state.video_playing(), "a song's cover");
    }

    #[test]
    fn album_art_is_not_video() {
        let mut state = PlaybackState::default();
        let tracks = Node::Array(vec![Node::map([
            ("id", 1.into()),
            ("type", "video".into()),
            ("albumart", true.into()),
            ("selected", true.into()),
        ])]);
        state.apply(&PlayerEvent::Property(Observed::TrackList, tracks));
        assert!(state.selected(TrackKind::Video).is_some_and(|track| track.image));
    }

    #[test]
    fn parses_buffered_ranges_and_buffering() {
        let mut state = PlaybackState::default();
        let cache = Node::map([(
            "seekable-ranges",
            Node::Array(vec![
                Node::map([("start", 0.0.into()), ("end", 42.5.into())]),
                Node::map([("start", 50.0.into()), ("end", 49.0.into())]),
            ]),
        )]);
        state.apply(&PlayerEvent::Property(Observed::DemuxerCacheState, cache));
        assert_eq!(state.buffered, vec![(0.0, 42.5)]);

        state.apply(&property(Observed::CacheBufferingState, 40_i64));
        assert_eq!(state.buffering, None, "buffering percentage alone does not mean waiting");
        state.apply(&property(Observed::PausedForCache, true));
        state.apply(&property(Observed::CacheBufferingState, 55_i64));
        assert_eq!(state.buffering, Some(55));
        state.apply(&property(Observed::PausedForCache, false));
        assert_eq!(state.buffering, None);
    }

    #[test]
    fn video_size_needs_both_sides() {
        let mut state = PlaybackState::default();
        state.apply(&property(Observed::VideoWidth, 1920_i64));
        assert_eq!(state.video_size(), None);
        state.apply(&property(Observed::VideoHeight, 1080_i64));
        assert_eq!(state.video_size(), Some((1920, 1080)));
    }
}
