//! Typed events delivered from the libmpv event thread to the UI thread.

use super::mpv::{EndReason, Format};
use super::node::Node;

/// Properties the engine observes. The discriminant doubles as the
/// observation id passed to libmpv.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum Observed {
    Pause = 1,
    IdleActive,
    EofReached,
    Seeking,
    PausedForCache,
    CacheBufferingState,
    TimePos,
    Duration,
    Seekable,
    Volume,
    Mute,
    Speed,
    MediaTitle,
    Path,
    TrackList,
    ChapterList,
    Chapter,
    VideoWidth,
    VideoHeight,
    DemuxerCacheState,
    HwdecCurrent,
    SubDelay,
    AudioDelay,
    SubVisibility,
    VideoRotate,
    VideoZoom,
    VideoAspectOverride,
    AudioDevice,
    AudioDeviceList,
    LoopFile,
}

impl Observed {
    pub const ALL: [Observed; 30] = [
        Observed::Pause,
        Observed::IdleActive,
        Observed::EofReached,
        Observed::Seeking,
        Observed::PausedForCache,
        Observed::CacheBufferingState,
        Observed::TimePos,
        Observed::Duration,
        Observed::Seekable,
        Observed::Volume,
        Observed::Mute,
        Observed::Speed,
        Observed::MediaTitle,
        Observed::Path,
        Observed::TrackList,
        Observed::ChapterList,
        Observed::Chapter,
        Observed::VideoWidth,
        Observed::VideoHeight,
        Observed::DemuxerCacheState,
        Observed::HwdecCurrent,
        Observed::SubDelay,
        Observed::AudioDelay,
        Observed::SubVisibility,
        Observed::VideoRotate,
        Observed::VideoZoom,
        Observed::VideoAspectOverride,
        Observed::AudioDevice,
        Observed::AudioDeviceList,
        Observed::LoopFile,
    ];

    pub fn id(self) -> u64 {
        self as u64
    }

    pub fn from_id(id: u64) -> Option<Observed> {
        Observed::ALL.into_iter().find(|observed| observed.id() == id)
    }

    /// The libmpv property name and the format to observe it in.
    pub fn property(self) -> (&'static str, Format) {
        match self {
            Observed::Pause => ("pause", Format::Flag),
            Observed::IdleActive => ("idle-active", Format::Flag),
            Observed::EofReached => ("eof-reached", Format::Flag),
            Observed::Seeking => ("seeking", Format::Flag),
            Observed::PausedForCache => ("paused-for-cache", Format::Flag),
            Observed::CacheBufferingState => ("cache-buffering-state", Format::Int64),
            Observed::TimePos => ("time-pos", Format::Double),
            Observed::Duration => ("duration", Format::Double),
            Observed::Seekable => ("seekable", Format::Flag),
            Observed::Volume => ("volume", Format::Double),
            Observed::Mute => ("mute", Format::Flag),
            Observed::Speed => ("speed", Format::Double),
            Observed::MediaTitle => ("media-title", Format::String),
            Observed::Path => ("path", Format::String),
            Observed::TrackList => ("track-list", Format::Node),
            Observed::ChapterList => ("chapter-list", Format::Node),
            Observed::Chapter => ("chapter", Format::Int64),
            Observed::VideoWidth => ("dwidth", Format::Int64),
            Observed::VideoHeight => ("dheight", Format::Int64),
            Observed::DemuxerCacheState => ("demuxer-cache-state", Format::Node),
            Observed::HwdecCurrent => ("hwdec-current", Format::String),
            Observed::SubDelay => ("sub-delay", Format::Double),
            Observed::AudioDelay => ("audio-delay", Format::Double),
            Observed::SubVisibility => ("sub-visibility", Format::Flag),
            Observed::VideoRotate => ("video-rotate", Format::Int64),
            Observed::VideoZoom => ("video-zoom", Format::Double),
            Observed::VideoAspectOverride => ("video-aspect-override", Format::String),
            Observed::AudioDevice => ("audio-device", Format::String),
            Observed::AudioDeviceList => ("audio-device-list", Format::Node),
            Observed::LoopFile => ("loop-file", Format::String),
        }
    }

    /// Properties that change many times per second. The event thread sends
    /// only their latest value, at a limited rate.
    pub fn is_high_frequency(self) -> bool {
        matches!(self, Observed::TimePos | Observed::DemuxerCacheState)
    }
}

/// Identifies the command an asynchronous reply belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub enum Request {
    Other = 0,
    Load = 1,
    Seek = 2,
    AddSubtitle = 3,
    Screenshot = 4,
}

impl Request {
    pub fn from_id(id: u64) -> Request {
        match id {
            1 => Request::Load,
            2 => Request::Seek,
            3 => Request::AddSubtitle,
            4 => Request::Screenshot,
            _ => Request::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    Property(Observed, Node),
    FileStarted,
    FileLoaded,
    FileEnded {
        reason: EndReason,
        error: Option<String>,
    },
    /// Playback resumed after a seek or after loading.
    Restarted,
    CommandReply {
        request: Request,
        error: Option<String>,
    },
    Shutdown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observation_ids_are_unique_and_round_trip() {
        for observed in Observed::ALL {
            assert_eq!(Observed::from_id(observed.id()), Some(observed));
        }
        let mut names: Vec<_> = Observed::ALL.iter().map(|observed| observed.property().0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Observed::ALL.len());
        assert_eq!(Observed::from_id(0), None);
    }

    #[test]
    fn requests_round_trip() {
        for request in [Request::Other, Request::Load, Request::Seek, Request::AddSubtitle, Request::Screenshot] {
            assert_eq!(Request::from_id(request as u64), request);
        }
    }
}
