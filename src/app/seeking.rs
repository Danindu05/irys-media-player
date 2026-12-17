//! Seeks go to libmpv one at a time. A seek asked for while another is still
//! running waits, and only the newest waiting one is kept, so a burst of
//! jumps costs at most two seeks: the one running and the last one asked for.
//! Starting a new seek would throw away the decoding the running one has
//! done, which for long-GOP video such as x265 can take a second or more.

use std::time::{Duration, Instant};

/// How long a seek may run before the next one goes ahead anyway, in case
/// libmpv never reports that it finished.
const STALL: Duration = Duration::from_secs(3);

/// Where to seek to, and whether to land exactly there rather than on a
/// keyframe nearby, which is faster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seek {
    pub seconds: f64,
    pub exact: bool,
}

#[derive(Debug, Default)]
pub(super) struct SeekQueue {
    /// The seek libmpv is working on, and when it was sent.
    running: Option<(Seek, Instant)>,
    /// The newest seek asked for while one was running.
    waiting: Option<Seek>,
}

impl SeekQueue {
    /// Where playback is heading: the newest seek asked for that has not
    /// finished. Relative jumps start from here, so quick presses add up.
    pub(super) fn target(&self) -> Option<f64> {
        self.waiting.or(self.running.map(|(seek, _)| seek)).map(|seek| seek.seconds)
    }

    /// Asks for a seek, and returns it if it is to be sent now.
    pub(super) fn request(&mut self, seek: Seek, now: Instant) -> Option<Seek> {
        if self.running.is_some_and(|(_, sent)| now.saturating_duration_since(sent) < STALL) {
            self.waiting = Some(seek);
            return None;
        }
        self.waiting = None;
        self.running = Some((seek, now));
        Some(seek)
    }

    /// The running seek finished or failed. Returns the waiting seek, if
    /// any, which is to be sent now.
    pub(super) fn finished(&mut self, now: Instant) -> Option<Seek> {
        self.running = None;
        let seek = self.waiting.take()?;
        self.running = Some((seek, now));
        Some(seek)
    }

    /// Forgets every seek, for a new file.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exact(seconds: f64) -> Seek {
        Seek { seconds, exact: true }
    }

    #[test]
    fn sends_a_seek_at_once_when_none_is_running() {
        let mut queue = SeekQueue::default();
        let now = Instant::now();
        assert_eq!(queue.target(), None);
        assert_eq!(queue.request(exact(10.0), now), Some(exact(10.0)));
        assert_eq!(queue.target(), Some(10.0));
        assert_eq!(queue.finished(now), None);
        assert_eq!(queue.target(), None);
        assert_eq!(queue.request(exact(20.0), now), Some(exact(20.0)));
    }

    #[test]
    fn keeps_only_the_newest_seek_while_one_runs() {
        let mut queue = SeekQueue::default();
        let now = Instant::now();
        queue.request(exact(10.0), now);
        let fast = Seek { seconds: 15.0, exact: false };
        assert_eq!(queue.request(fast, now), None);
        assert_eq!(queue.request(exact(20.0), now), None);
        assert_eq!(queue.target(), Some(20.0));
        assert_eq!(queue.finished(now), Some(exact(20.0)));
        assert_eq!(queue.target(), Some(20.0));
        assert_eq!(queue.finished(now), None);
        assert_eq!(queue.target(), None);
    }

    #[test]
    fn a_stalled_seek_does_not_hold_up_the_next() {
        let mut queue = SeekQueue::default();
        let sent = Instant::now();
        queue.request(exact(10.0), sent);
        assert_eq!(queue.request(exact(20.0), sent + STALL / 2), None);
        let later = sent + STALL;
        assert_eq!(queue.request(exact(30.0), later), Some(exact(30.0)));
        assert_eq!(queue.target(), Some(30.0));
        assert_eq!(queue.finished(later), None);
    }

    #[test]
    fn clear_forgets_every_seek() {
        let mut queue = SeekQueue::default();
        let now = Instant::now();
        queue.request(exact(10.0), now);
        queue.request(exact(20.0), now);
        queue.clear();
        assert_eq!(queue.target(), None);
        assert_eq!(queue.finished(now), None);
        assert_eq!(queue.request(exact(5.0), now), Some(exact(5.0)));
    }
}
