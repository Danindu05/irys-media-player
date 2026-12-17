//! Keyboard shortcuts: actions, key combinations such as `Ctrl+Shift+O`,
//! the default bindings and user overrides from the settings file.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use slint::platform::Key;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    PlayPause,
    Stop,
    SeekBackShort,
    SeekForwardShort,
    SeekBackLong,
    SeekForwardLong,
    SeekStart,
    SeekEnd,
    FrameStep,
    FrameBackStep,
    Previous,
    Next,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    SpeedDown,
    SpeedUp,
    SpeedReset,
    CycleSubtitles,
    CycleAudio,
    SubtitleDelayLess,
    SubtitleDelayMore,
    Screenshot,
    ToggleFullscreen,
    ToggleCompact,
    Back,
    OpenFile,
    OpenFolder,
    OpenUrl,
    TogglePlaylist,
    MediaInfo,
    Settings,
    Quit,
}

impl Action {
    pub const ALL: [Action; 33] = [
        Action::PlayPause,
        Action::Stop,
        Action::SeekBackShort,
        Action::SeekForwardShort,
        Action::SeekBackLong,
        Action::SeekForwardLong,
        Action::SeekStart,
        Action::SeekEnd,
        Action::FrameStep,
        Action::FrameBackStep,
        Action::Previous,
        Action::Next,
        Action::VolumeUp,
        Action::VolumeDown,
        Action::ToggleMute,
        Action::SpeedDown,
        Action::SpeedUp,
        Action::SpeedReset,
        Action::CycleSubtitles,
        Action::CycleAudio,
        Action::SubtitleDelayLess,
        Action::SubtitleDelayMore,
        Action::Screenshot,
        Action::ToggleFullscreen,
        Action::ToggleCompact,
        Action::Back,
        Action::OpenFile,
        Action::OpenFolder,
        Action::OpenUrl,
        Action::TogglePlaylist,
        Action::MediaInfo,
        Action::Settings,
        Action::Quit,
    ];

    /// The name used in the settings file.
    pub fn id(self) -> &'static str {
        self.describe().0
    }

    /// A short description for the shortcuts list.
    pub fn label(self) -> &'static str {
        self.describe().1
    }

    pub fn default_keys(self) -> &'static [&'static str] {
        self.describe().2
    }

    fn describe(self) -> (&'static str, &'static str, &'static [&'static str]) {
        match self {
            Action::PlayPause => ("play-pause", "Play or pause", &["Space", "K"]),
            Action::Stop => ("stop", "Stop", &[]),
            Action::SeekBackShort => ("seek-back", "Back a few seconds", &["Left"]),
            Action::SeekForwardShort => ("seek-forward", "Forward a few seconds", &["Right"]),
            Action::SeekBackLong => ("seek-back-long", "Back 10 seconds", &["J"]),
            Action::SeekForwardLong => ("seek-forward-long", "Forward 10 seconds", &["L"]),
            Action::SeekStart => ("seek-start", "Go to the beginning", &["Home"]),
            Action::SeekEnd => ("seek-end", "Go near the end", &["End"]),
            Action::FrameStep => ("frame-step", "Next frame", &["Period"]),
            Action::FrameBackStep => ("frame-back-step", "Previous frame", &["Comma"]),
            Action::Previous => ("previous", "Previous file or chapter", &["P"]),
            Action::Next => ("next", "Next file or chapter", &["N"]),
            Action::VolumeUp => ("volume-up", "Volume up", &["Up"]),
            Action::VolumeDown => ("volume-down", "Volume down", &["Down"]),
            Action::ToggleMute => ("mute", "Mute", &["M"]),
            Action::SpeedDown => ("speed-down", "Slower", &["BracketLeft"]),
            Action::SpeedUp => ("speed-up", "Faster", &["BracketRight"]),
            Action::SpeedReset => ("speed-reset", "Normal speed", &["Backspace"]),
            Action::CycleSubtitles => ("cycle-subtitles", "Next subtitle track", &["C"]),
            Action::CycleAudio => ("cycle-audio", "Next audio track", &["A"]),
            Action::SubtitleDelayLess => ("subtitle-delay-less", "Subtitles earlier", &["Z"]),
            Action::SubtitleDelayMore => ("subtitle-delay-more", "Subtitles later", &["X"]),
            Action::Screenshot => ("screenshot", "Take a screenshot", &["S"]),
            Action::ToggleFullscreen => ("fullscreen", "Full screen", &["F", "F11"]),
            Action::ToggleCompact => ("compact", "Compact view", &["Ctrl+Shift+M"]),
            Action::Back => ("back", "Leave full screen or close a panel", &["Escape"]),
            Action::OpenFile => ("open-file", "Open files", &["Ctrl+O"]),
            Action::OpenFolder => ("open-folder", "Open a folder", &["Ctrl+Shift+O"]),
            Action::OpenUrl => ("open-url", "Open a URL", &["Ctrl+L"]),
            Action::TogglePlaylist => ("playlist", "Show or hide the playlist", &["Ctrl+P"]),
            Action::MediaInfo => ("media-info", "Media information", &["I"]),
            Action::Settings => ("settings", "Settings", &["Ctrl+Comma"]),
            Action::Quit => ("quit", "Quit", &["Ctrl+Q"]),
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|action| action.id() == id)
    }
}

/// Named keys and the character Slint uses for each.
const NAMED_KEYS: &[(&str, Key)] = &[
    ("Space", Key::Space),
    ("Left", Key::LeftArrow),
    ("Right", Key::RightArrow),
    ("Up", Key::UpArrow),
    ("Down", Key::DownArrow),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Escape", Key::Escape),
    ("Enter", Key::Return),
    ("Tab", Key::Tab),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Insert", Key::Insert),
    ("F1", Key::F1),
    ("F2", Key::F2),
    ("F3", Key::F3),
    ("F4", Key::F4),
    ("F5", Key::F5),
    ("F6", Key::F6),
    ("F7", Key::F7),
    ("F8", Key::F8),
    ("F9", Key::F9),
    ("F10", Key::F10),
    ("F11", Key::F11),
    ("F12", Key::F12),
];

/// Punctuation keys spelled out, so settings files stay readable.
const SYMBOL_KEYS: &[(&str, char)] = &[
    ("Comma", ','),
    ("Period", '.'),
    ("Plus", '+'),
    ("Minus", '-'),
    ("Equal", '='),
    ("Slash", '/'),
    ("Backslash", '\\'),
    ("BracketLeft", '['),
    ("BracketRight", ']'),
    ("Semicolon", ';'),
    ("Quote", '\''),
    ("Backquote", '`'),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    /// Lowercase for letters; Slint's private-use characters for named keys.
    pub key: char,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

impl KeyCombo {
    /// Parse text such as `Ctrl+Shift+O`, `Space` or `F11`.
    pub fn parse(text: &str) -> Option<KeyCombo> {
        let mut combo = KeyCombo { key: '\0', ctrl: false, shift: false, alt: false, meta: false };
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key_name, modifiers) = parts.split_last()?;
        for modifier in modifiers {
            match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => combo.ctrl = true,
                "shift" => combo.shift = true,
                "alt" => combo.alt = true,
                "meta" | "super" | "win" | "cmd" => combo.meta = true,
                _ => return None,
            }
        }
        combo.key = key_char(key_name)?;
        Some(combo)
    }

    /// Build a combination from a Slint key event.
    pub fn from_event(text: &str, ctrl: bool, shift: bool, alt: bool, meta: bool) -> Option<KeyCombo> {
        let mut chars = text.chars();
        let key = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        Some(KeyCombo { key: key.to_lowercase().next().unwrap_or(key), ctrl, shift, alt, meta })
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (enabled, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.meta, "Meta")] {
            if enabled {
                write!(f, "{name}+")?;
            }
        }
        if let Some((name, _)) = NAMED_KEYS.iter().find(|(_, key)| char::from(*key) == self.key) {
            f.write_str(name)
        } else if let Some((name, _)) = SYMBOL_KEYS.iter().find(|(_, symbol)| *symbol == self.key) {
            f.write_str(name)
        } else {
            write!(f, "{}", self.key.to_uppercase())
        }
    }
}

fn key_char(name: &str) -> Option<char> {
    if let Some((_, key)) = NAMED_KEYS.iter().find(|(named, _)| named.eq_ignore_ascii_case(name)) {
        return Some(char::from(*key));
    }
    if let Some((_, symbol)) = SYMBOL_KEYS.iter().find(|(named, _)| named.eq_ignore_ascii_case(name)) {
        return Some(*symbol);
    }
    let mut chars = name.chars();
    let single = chars.next()?;
    (chars.next().is_none() && single.is_alphanumeric()).then(|| single.to_lowercase().next().unwrap_or(single))
}

#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: HashMap<KeyCombo, Action>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap::new(&BTreeMap::new()).0
    }
}

impl Keymap {
    /// Defaults plus `overrides` (action id → key list). A key given to one
    /// action is taken away from any other. Returns problems found in the
    /// overrides, for the log.
    pub fn new(overrides: &BTreeMap<String, Vec<String>>) -> (Keymap, Vec<String>) {
        let mut problems = Vec::new();
        let mut bindings = HashMap::new();
        let overridden: Vec<Action> = overrides.keys().filter_map(|id| Action::from_id(id)).collect();
        for action in Action::ALL.into_iter().filter(|action| !overridden.contains(action)) {
            for key in action.default_keys() {
                if let Some(combo) = KeyCombo::parse(key) {
                    bindings.insert(combo, action);
                }
            }
        }
        for (id, keys) in overrides {
            let Some(action) = Action::from_id(id) else {
                problems.push(format!("unknown shortcut action \"{id}\""));
                continue;
            };
            for key in keys {
                match KeyCombo::parse(key) {
                    Some(combo) => {
                        bindings.insert(combo, action);
                    }
                    None => problems.push(format!("invalid key \"{key}\" for {id}")),
                }
            }
        }
        (Keymap { bindings }, problems)
    }

    pub fn action_for(&self, combo: &KeyCombo) -> Option<Action> {
        self.bindings.get(combo).copied()
    }

    /// Keys bound to `action`, formatted for display, sorted.
    pub fn keys_for(&self, action: Action) -> Vec<String> {
        let mut keys: Vec<String> =
            self.bindings.iter().filter(|(_, bound)| **bound == action).map(|(combo, _)| combo.to_string()).collect();
        keys.sort_by_key(|key| (key.len(), key.clone()));
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_unique_id_and_valid_defaults() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
            for key in action.default_keys() {
                assert!(KeyCombo::parse(key).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn default_bindings_do_not_conflict() {
        let mut seen = HashMap::new();
        for action in Action::ALL {
            for key in action.default_keys() {
                let combo = KeyCombo::parse(key).unwrap();
                assert!(seen.insert(combo, action).is_none(), "{key} is bound twice");
            }
        }
    }

    #[test]
    fn parses_and_formats_combinations() {
        let combo = KeyCombo::parse("ctrl+shift+o").unwrap();
        assert!(combo.ctrl && combo.shift && !combo.alt);
        assert_eq!(combo.key, 'o');
        assert_eq!(combo.to_string(), "Ctrl+Shift+O");
        assert_eq!(KeyCombo::parse("Ctrl+Comma").unwrap().to_string(), "Ctrl+Comma");
        assert_eq!(KeyCombo::parse("space").unwrap().to_string(), "Space");
        assert_eq!(KeyCombo::parse("F11").unwrap().to_string(), "F11");
        assert_eq!(KeyCombo::parse("Hyper+K"), None);
        assert_eq!(KeyCombo::parse("Ctrl+"), None);
        assert_eq!(KeyCombo::parse("NotAKey"), None);
    }

    #[test]
    fn matches_slint_key_events() {
        let keymap = Keymap::default();
        let left = String::from(char::from(Key::LeftArrow));
        let action =
            |text: &str, ctrl, shift| keymap.action_for(&KeyCombo::from_event(text, ctrl, shift, false, false)?);
        assert_eq!(action(" ", false, false), Some(Action::PlayPause));
        assert_eq!(action(&left, false, false), Some(Action::SeekBackShort));
        assert_eq!(action("o", true, false), Some(Action::OpenFile));
        assert_eq!(action("O", true, true), Some(Action::OpenFolder), "Shift turns letters uppercase");
        assert_eq!(action(",", true, false), Some(Action::Settings));
        assert_eq!(action(".", false, false), Some(Action::FrameStep));
        assert_eq!(action("o", false, false), None);
        assert_eq!(action("", false, false), None);
    }

    #[test]
    fn overrides_replace_defaults_and_steal_keys() {
        let mut overrides = BTreeMap::new();
        overrides.insert("screenshot".to_owned(), vec!["Ctrl+S".to_owned(), "M".to_owned()]);
        overrides.insert("no-such-action".to_owned(), vec!["Q".to_owned()]);
        overrides.insert("mute".to_owned(), vec!["Bogus+Key".to_owned()]);
        let (keymap, problems) = Keymap::new(&overrides);
        assert_eq!(problems.len(), 2);
        assert_eq!(keymap.keys_for(Action::Screenshot), ["M", "Ctrl+S"]);
        assert_eq!(keymap.action_for(&KeyCombo::parse("S").unwrap()), None, "the old default is gone");
        assert!(keymap.keys_for(Action::ToggleMute).is_empty());
        assert_eq!(keymap.keys_for(Action::PlayPause), ["K", "Space"]);
    }
}
