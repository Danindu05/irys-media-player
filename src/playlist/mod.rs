//! The play queue: ordering, shuffle and repeat. Pure logic with no I/O, so
//! every navigation rule is unit tested.

pub mod m3u;

use crate::player::media::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Repeat {
    #[default]
    Off,
    /// Repeat the current item forever.
    One,
    /// Start again from the first item after the last one.
    All,
}

impl Repeat {
    pub fn cycle(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub source: Source,
    pub title: String,
    pub duration: Option<f64>,
    /// Play from the beginning the next time, ignoring where it was left
    /// (`--no-resume`).
    pub start_over: bool,
}

impl Item {
    pub fn new(source: Source) -> Item {
        let title = source.display_name();
        Item { source, title, duration: None, start_over: false }
    }
}

#[derive(Debug, Clone)]
pub struct Playlist {
    items: Vec<Item>,
    current: Option<usize>,
    repeat: Repeat,
    shuffle: bool,
    /// Play order as indices into `items`; the identity when not shuffled.
    order: Vec<usize>,
    rng: XorShift,
}

impl Default for Playlist {
    fn default() -> Self {
        Playlist::with_seed(seed_from_time())
    }
}

impl Playlist {
    pub fn with_seed(seed: u64) -> Playlist {
        Playlist {
            items: Vec::new(),
            current: None,
            repeat: Repeat::Off,
            shuffle: false,
            order: Vec::new(),
            rng: XorShift::new(seed),
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn current_item(&self) -> Option<&Item> {
        self.current.and_then(|index| self.items.get(index))
    }

    pub fn item_mut(&mut self, index: usize) -> Option<&mut Item> {
        self.items.get_mut(index)
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Replace the queue and make `start` current.
    pub fn replace(&mut self, items: Vec<Item>, start: usize) {
        self.items = items;
        self.current = (!self.items.is_empty()).then(|| start.min(self.items.len() - 1));
        self.rebuild_order();
    }

    /// Append items; returns the index of the first appended one.
    pub fn append(&mut self, items: Vec<Item>) -> usize {
        let first = self.items.len();
        self.items.extend(items);
        if self.shuffle {
            // New items go to random places after the current position.
            for index in first..self.items.len() {
                let after = self.order_position().map_or(0, |position| position + 1);
                let slot = after + self.rng.below(self.order.len() - after + 1);
                self.order.insert(slot, index);
            }
        } else {
            self.order.extend(first..self.items.len());
        }
        first
    }

    pub fn set_current(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.current = Some(index);
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, index: usize) -> Option<Item> {
        if index >= self.items.len() {
            return None;
        }
        let item = self.items.remove(index);
        self.order.retain(|&entry| entry != index);
        for entry in &mut self.order {
            if *entry > index {
                *entry -= 1;
            }
        }
        self.current = match self.current {
            Some(current) if current == index => None,
            Some(current) if current > index => Some(current - 1),
            other => other,
        };
        Some(item)
    }

    /// Move the item at `from` so it ends up at index `to`.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let len = self.items.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        let remap = |index: usize| -> usize {
            if index == from {
                to
            } else if from < to && index > from && index <= to {
                index - 1
            } else if to < from && index >= to && index < from {
                index + 1
            } else {
                index
            }
        };
        self.current = self.current.map(remap);
        if self.shuffle {
            for entry in &mut self.order {
                *entry = remap(*entry);
            }
        } else {
            self.order = (0..len).collect();
        }
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.order.clear();
        self.current = None;
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle != shuffle {
            self.shuffle = shuffle;
            self.rebuild_order();
        }
    }

    /// The item to play after the current one. `automatic` is true when the
    /// current item finished by itself; then `Repeat::One` repeats it.
    pub fn next_index(&self, automatic: bool) -> Option<usize> {
        if automatic && self.repeat == Repeat::One {
            return self.current;
        }
        let position = match self.order_position() {
            Some(position) => position + 1,
            None => 0,
        };
        match self.order.get(position) {
            Some(&index) => Some(index),
            None if self.repeat == Repeat::All || (!automatic && self.repeat == Repeat::One) => {
                self.order.first().copied()
            }
            None => None,
        }
    }

    pub fn previous_index(&self) -> Option<usize> {
        match self.order_position() {
            Some(0) if self.repeat != Repeat::Off => self.order.last().copied(),
            Some(0) | None => None,
            Some(position) => self.order.get(position - 1).copied(),
        }
    }

    fn order_position(&self) -> Option<usize> {
        let current = self.current?;
        self.order.iter().position(|&index| index == current)
    }

    fn rebuild_order(&mut self) {
        self.order = (0..self.items.len()).collect();
        if self.shuffle {
            // Fisher–Yates, then put the current item first so shuffling
            // never jumps away from what is playing.
            for index in (1..self.order.len()).rev() {
                let other = self.rng.below(index + 1);
                self.order.swap(index, other);
            }
            if let Some(current) = self.current
                && let Some(position) = self.order.iter().position(|&index| index == current)
            {
                self.order.remove(position);
                self.order.insert(0, current);
            }
        }
    }
}

fn seed_from_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9, |time| time.as_nanos() as u64)
}

/// A tiny xorshift generator: shuffling needs variety, not cryptography.
#[derive(Debug, Clone)]
struct XorShift(u64);

impl XorShift {
    fn new(seed: u64) -> XorShift {
        XorShift(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A value in `0..bound` (`bound` must be non-zero).
    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(count: usize) -> Playlist {
        let mut playlist = Playlist::with_seed(42);
        let items = (0..count).map(|index| Item::new(Source::File(format!("/media/{index}.mkv").into()))).collect();
        playlist.replace(items, 0);
        playlist
    }

    #[test]
    fn walks_forward_and_back_in_order() {
        let mut playlist = playlist(3);
        assert_eq!(playlist.current(), Some(0));
        assert_eq!(playlist.previous_index(), None);
        assert_eq!(playlist.next_index(true), Some(1));
        playlist.set_current(2);
        assert_eq!(playlist.next_index(true), None);
        assert_eq!(playlist.next_index(false), None);
        assert_eq!(playlist.previous_index(), Some(1));
        assert_eq!(playlist.current_item().unwrap().title, "2");
    }

    #[test]
    fn repeat_modes() {
        let mut playlist = playlist(3);
        playlist.set_current(2);
        playlist.set_repeat(Repeat::All);
        assert_eq!(playlist.next_index(true), Some(0));
        playlist.set_current(0);
        assert_eq!(playlist.previous_index(), Some(2));
        playlist.set_repeat(Repeat::One);
        assert_eq!(playlist.next_index(true), Some(0), "an item that ends by itself repeats");
        assert_eq!(playlist.next_index(false), Some(1), "the next button still moves on");
        assert_eq!(Repeat::Off.cycle(), Repeat::All);
        assert_eq!(Repeat::All.cycle(), Repeat::One);
        assert_eq!(Repeat::One.cycle(), Repeat::Off);
    }

    #[test]
    fn shuffle_visits_everything_once_starting_from_current() {
        let mut playlist = playlist(20);
        playlist.set_current(7);
        playlist.set_shuffle(true);
        let mut visited = vec![7];
        while let Some(next) = playlist.next_index(true) {
            playlist.set_current(next);
            visited.push(next);
        }
        let mut sorted = visited.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(visited, (0..20).collect::<Vec<_>>());
        playlist.set_shuffle(false);
        playlist.set_current(3);
        assert_eq!(playlist.next_index(true), Some(4));
    }

    #[test]
    fn removing_keeps_current_consistent() {
        let mut playlist = playlist(4);
        playlist.set_current(2);
        playlist.remove(0);
        assert_eq!(playlist.current(), Some(1));
        assert_eq!(playlist.current_item().unwrap().title, "2");
        playlist.remove(1);
        assert_eq!(playlist.current(), None);
        assert_eq!(playlist.next_index(true), Some(0));
        assert!(playlist.remove(10).is_none());
    }

    #[test]
    fn moving_items_follows_the_current_one() {
        let mut playlist = playlist(4);
        playlist.set_current(1);
        assert!(playlist.move_item(1, 3));
        assert_eq!(playlist.current(), Some(3));
        let titles: Vec<_> = playlist.items().iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["0", "2", "3", "1"]);
        assert!(playlist.move_item(3, 0));
        assert_eq!(playlist.current(), Some(0));
        assert!(!playlist.move_item(0, 9));
    }

    #[test]
    fn appending_while_shuffled_keeps_every_item_reachable() {
        let mut playlist = playlist(3);
        playlist.set_shuffle(true);
        let first = playlist.append(vec![Item::new(Source::Url("https://example.com/a.mp4".into()))]);
        assert_eq!(first, 3);
        let mut order = playlist.order.clone();
        order.sort_unstable();
        assert_eq!(order, vec![0, 1, 2, 3]);
        assert_eq!(playlist.order[0], 0, "the current item stays first");
    }

    #[test]
    fn empty_playlists_are_safe() {
        let mut playlist = Playlist::with_seed(1);
        playlist.replace(Vec::new(), 5);
        assert_eq!(playlist.current(), None);
        assert_eq!(playlist.next_index(true), None);
        assert_eq!(playlist.previous_index(), None);
        playlist.set_shuffle(true);
        assert!(playlist.is_empty());
    }
}
