//! What the settings window shows, and how a change made there updates the
//! configuration.
//!
//! Plain data and logic, kept apart from the window so it can be tested.

use crate::config::{Accent, Config, HardwareDecoding, Scaling, ThemeMode, VideoQuality};
use crate::playlist::Repeat;
use crate::ui::shortcuts::{Action, KeyCombo, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Playback,
    Video,
    Audio,
    Subtitles,
    Interface,
    Shortcuts,
    Privacy,
    About,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::General,
        Section::Playback,
        Section::Video,
        Section::Audio,
        Section::Subtitles,
        Section::Interface,
        Section::Shortcuts,
        Section::Privacy,
        Section::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Playback => "Playback",
            Section::Video => "Video",
            Section::Audio => "Audio",
            Section::Subtitles => "Subtitles",
            Section::Interface => "Interface",
            Section::Shortcuts => "Keyboard shortcuts",
            Section::Privacy => "Privacy",
            Section::About => "About",
        }
    }
}

/// The control a row shows on its right.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    /// A heading for the rows below it.
    Header,
    /// The logo and name at the top of About.
    Hero,
    Switch(bool),
    Choice {
        options: Vec<String>,
        selected: usize,
    },
    Slider {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        text: String,
    },
    Text {
        value: String,
        placeholder: &'static str,
    },
    Swatches {
        colors: Vec<&'static str>,
        names: Vec<&'static str>,
        selected: Option<usize>,
    },
    Button(&'static str),
    Shortcut(Vec<String>),
    Info(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub control: Control,
    pub enabled: bool,
}

/// A value entered in the settings window.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Index(usize),
    Number(f64),
    Text(String),
    /// A button was pressed.
    Pressed,
}

/// What has to happen after a change, beyond saving the settings file.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// The setting is read when it is next needed.
    None,
    /// Theme or interface options changed.
    Interface,
    /// Set these libmpv properties now.
    Player(Vec<(&'static str, String)>),
    Repeat,
    Shortcuts,
    History,
    ClearHistory,
    ClearPositions,
    ResetAll,
}

/// Facts from outside the configuration that some rows show.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// Audio outputs as (libmpv name, description).
    pub audio_devices: Vec<(String, String)>,
    pub mpv_version: String,
    pub ffmpeg_version: String,
    pub config_file: String,
}

const THEMES: &[(&str, ThemeMode)] =
    &[("Dark", ThemeMode::Dark), ("Light", ThemeMode::Light), ("Same as the system", ThemeMode::System)];

/// Accent presets: name, colour (matching ui/theme.slint) and setting.
const ACCENTS: &[(&str, &str, Accent)] = &[
    ("Blue", "#3B82F6", Accent::Blue),
    ("Indigo", "#6366F1", Accent::Indigo),
    ("Violet", "#8B5CF6", Accent::Violet),
    ("Teal", "#14B8A6", Accent::Teal),
    ("Rose", "#F43F5E", Accent::Rose),
    ("Amber", "#F59E0B", Accent::Amber),
];

const REPEATS: &[(&str, Repeat)] = &[("Off", Repeat::Off), ("Repeat one", Repeat::One), ("Repeat all", Repeat::All)];

const SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

const DECODERS: &[(&str, HardwareDecoding)] = &[
    ("Automatic", HardwareDecoding::Auto),
    ("Automatic, copy frames back", HardwareDecoding::Copy),
    ("Off", HardwareDecoding::Off),
];

const QUALITIES: &[(&str, VideoQuality)] =
    &[("Fast", VideoQuality::Fast), ("Balanced", VideoQuality::Balanced), ("High", VideoQuality::High)];

const SCALINGS: &[(&str, Scaling)] =
    &[("Fit to the window", Scaling::Fit), ("Fill and crop", Scaling::Crop), ("Stretch", Scaling::Stretch)];

const ASPECTS: &[(&str, &str)] =
    &[("Automatic", "auto"), ("16:9", "16:9"), ("4:3", "4:3"), ("21:9", "21:9"), ("2.35:1", "2.35:1"), ("1:1", "1:1")];

const TEXT_COLORS: &[(&str, &str)] = &[
    ("White", "#FFFFFF"),
    ("Yellow", "#FFE14D"),
    ("Cyan", "#5EEAF5"),
    ("Green", "#86EFAC"),
    ("Pink", "#F9A8D4"),
    ("Grey", "#CBD5E1"),
];

const OUTLINE_COLORS: &[(&str, &str)] =
    &[("Black", "#000000"), ("Dark grey", "#333333"), ("Navy", "#0B1F4D"), ("White", "#FFFFFF")];

/// Subtitle file encodings, as names libmpv's iconv understands.
const ENCODINGS: &[(&str, &str)] = &[
    ("Automatic", "auto"),
    ("Unicode (UTF-8)", "utf-8"),
    ("Western (Windows-1252)", "cp1252"),
    ("Central European (Windows-1250)", "cp1250"),
    ("Cyrillic (Windows-1251)", "cp1251"),
    ("Greek (Windows-1253)", "cp1253"),
    ("Turkish (Windows-1254)", "cp1254"),
    ("Hebrew (Windows-1255)", "cp1255"),
    ("Arabic (Windows-1256)", "cp1256"),
    ("Baltic (Windows-1257)", "cp1257"),
    ("Vietnamese (Windows-1258)", "cp1258"),
    ("Thai (Windows-874)", "cp874"),
    ("Chinese, simplified (GB18030)", "gb18030"),
    ("Chinese, traditional (Big5)", "big5"),
    ("Japanese (Shift JIS)", "shift_jis"),
    ("Korean (EUC-KR)", "euc-kr"),
];

/// The rows of `section` for the current settings.
pub fn rows(section: Section, config: &Config, context: &Context) -> Vec<Row> {
    match section {
        Section::General => general(config),
        Section::Playback => playback(config),
        Section::Video => video(config),
        Section::Audio => audio(config, context),
        Section::Subtitles => subtitles(config),
        Section::Interface => interface(config),
        Section::Shortcuts => shortcuts(config),
        Section::Privacy => privacy(config),
        Section::About => about(context),
    }
}

fn row(key: &str, label: &str, detail: &str, control: Control) -> Row {
    Row { key: key.into(), label: label.into(), detail: detail.into(), control, enabled: true }
}

fn switch(key: &str, label: &str, detail: &str, on: bool) -> Row {
    row(key, label, detail, Control::Switch(on))
}

fn choice<T: PartialEq + Copy>(key: &str, label: &str, detail: &str, table: &[(&str, T)], current: T) -> Row {
    let options = table.iter().map(|(name, _)| (*name).to_owned()).collect();
    let selected = table.iter().position(|(_, value)| *value == current).unwrap_or(0);
    row(key, label, detail, Control::Choice { options, selected })
}

/// A choice between strings that keeps an unlisted current value selectable.
fn string_choice(key: &str, label: &str, detail: &str, table: &[(&str, &str)], current: &str) -> Row {
    let mut options: Vec<String> = table.iter().map(|(name, _)| (*name).to_owned()).collect();
    let selected = match table.iter().position(|(_, value)| value.eq_ignore_ascii_case(current)) {
        Some(index) => index,
        None => {
            options.push(current.to_owned());
            options.len() - 1
        }
    };
    row(key, label, detail, Control::Choice { options, selected })
}

fn slider(key: &str, label: &str, detail: &str, value: f64, range: (f64, f64, f64), text: String) -> Row {
    let (min, max, step) = range;
    row(key, label, detail, Control::Slider { value, min, max, step, text })
}

fn swatches(key: &str, label: &str, table: &[(&'static str, &'static str)], current: &str) -> Row {
    let selected = table.iter().position(|(_, color)| color.eq_ignore_ascii_case(current));
    let names = table.iter().map(|(name, _)| *name).collect();
    let colors = table.iter().map(|(_, color)| *color).collect();
    row(key, label, "", Control::Swatches { colors, names, selected })
}

fn general(config: &Config) -> Vec<Row> {
    let accent = ACCENTS.iter().position(|(_, _, accent)| *accent == config.interface.accent);
    vec![
        choice("general.theme", "Theme", "Dark, light or the same as the system", THEMES, config.general.theme),
        row(
            "interface.accent",
            "Accent colour",
            "Used for highlights, buttons and the seek bar",
            Control::Swatches {
                colors: ACCENTS.iter().map(|(_, color, _)| *color).collect(),
                names: ACCENTS.iter().map(|(name, _, _)| *name).collect(),
                selected: accent,
            },
        ),
        switch(
            "general.custom_title_bar",
            "Irys title bar",
            "Turn off to use the system's window frame",
            config.general.custom_title_bar,
        ),
        switch(
            "general.single_instance",
            "Open files in the running window",
            "Instead of starting another copy of Irys",
            config.general.single_instance,
        ),
        switch("general.remember_window", "Remember window size and position", "", config.general.remember_window),
        row("general.reset", "Reset all settings", "Restore every setting to its default", Control::Button("Reset")),
    ]
}

fn playback(config: &Config) -> Vec<Row> {
    let playback = &config.playback;
    let mut speeds: Vec<String> = SPEEDS.iter().map(|speed| speed_label(*speed)).collect();
    let selected = match SPEEDS.iter().position(|speed| (speed - playback.default_speed).abs() < 0.001) {
        Some(index) => index,
        None => {
            speeds.push(speed_label(playback.default_speed));
            speeds.len() - 1
        }
    };
    vec![
        switch("playback.resume", "Resume where you left off", "For files you did not finish", playback.resume),
        switch("playback.autoplay", "Play files as soon as they open", "", playback.autoplay),
        switch(
            "playback.autoplay_next",
            "Play the next item automatically",
            "When a file in the playlist ends",
            playback.autoplay_next,
        ),
        choice("playback.repeat", "Repeat", "", REPEATS, playback.repeat),
        row("playback.default_speed", "Speed", "", Control::Choice { options: speeds, selected }),
        switch(
            "playback.remember_speed",
            "Remember each file's speed",
            "Open a file at the speed it last played at",
            playback.remember_speed,
        ),
        slider(
            "playback.seek_short",
            "Short skip",
            "Left and Right arrow keys",
            playback.seek_short,
            (1.0, 60.0, 1.0),
            seconds(playback.seek_short),
        ),
        slider(
            "playback.seek_long",
            "Long skip",
            "J and L keys",
            playback.seek_long,
            (5.0, 300.0, 5.0),
            seconds(playback.seek_long),
        ),
    ]
}

fn video(config: &Config) -> Vec<Row> {
    let video = &config.video;
    let picture = |key: &str, label: &str, value: i64| {
        slider(key, label, "", value as f64, (-100.0, 100.0, 1.0), signed(value as f64, 0, ""))
    };
    vec![
        choice(
            "video.hardware_decoding",
            "Hardware decoding",
            "Uses the graphics card when it is known to work",
            DECODERS,
            video.hardware_decoding,
        ),
        choice("video.quality", "Scaling quality", "High needs a faster graphics card", QUALITIES, video.quality),
        choice("video.scaling", "Picture size", "", SCALINGS, video.scaling),
        string_choice(
            "video.aspect",
            "Aspect ratio",
            "Automatic uses the ratio stored in the file",
            ASPECTS,
            &video.aspect,
        ),
        picture("video.brightness", "Brightness", video.brightness),
        picture("video.contrast", "Contrast", video.contrast),
        picture("video.saturation", "Saturation", video.saturation),
        switch("video.deband", "Reduce banding", "Smooths visible steps in gradients", video.deband),
    ]
}

fn audio(config: &Config, context: &Context) -> Vec<Row> {
    let audio = &config.audio;
    let mut devices = vec!["Automatic".to_owned()];
    devices.extend(context.audio_devices.iter().map(|(_, description)| description.clone()));
    let selected = if audio.device == "auto" {
        0
    } else {
        match context.audio_devices.iter().position(|(name, _)| *name == audio.device) {
            Some(index) => index + 1,
            None => {
                devices.push(format!("{} (not connected)", audio.device));
                devices.len() - 1
            }
        }
    };
    let mut volume = slider(
        "audio.volume",
        "Volume at start",
        "Used when the volume is not remembered",
        audio.volume,
        (0.0, 100.0, 1.0),
        percent(audio.volume),
    );
    volume.enabled = !audio.remember_volume;
    vec![
        row("audio.device", "Output device", "", Control::Choice { options: devices, selected }),
        switch(
            "audio.remember_volume",
            "Remember volume",
            "Keep the last volume between sessions",
            audio.remember_volume,
        ),
        volume,
        row(
            "audio.languages",
            "Preferred languages",
            "Language codes in order of preference",
            Control::Text { value: audio.languages.replace(',', ", "), placeholder: "en, si, ta" },
        ),
        slider(
            "audio.delay",
            "Audio delay",
            "Positive values play the sound later",
            audio.delay,
            (-10.0, 10.0, 0.05),
            signed(audio.delay, 2, " s"),
        ),
    ]
}

fn subtitles(config: &Config) -> Vec<Row> {
    let subtitles = &config.subtitles;
    vec![
        switch("subtitles.enabled", "Show subtitles", "Pick a track when a file opens", subtitles.enabled),
        switch(
            "subtitles.auto_load",
            "Load matching subtitle files",
            "Files next to the video with a similar name",
            subtitles.auto_load,
        ),
        row(
            "subtitles.languages",
            "Preferred languages",
            "Language codes in order of preference",
            Control::Text { value: subtitles.languages.replace(',', ", "), placeholder: "si, ta, en" },
        ),
        string_choice(
            "subtitles.encoding",
            "Character encoding",
            "For subtitle files that are not Unicode",
            ENCODINGS,
            &subtitles.encoding,
        ),
        row("subtitles.appearance", "Appearance", "", Control::Header),
        row(
            "subtitles.font",
            "Font",
            "Leave empty for the default font",
            Control::Text { value: subtitles.font.clone(), placeholder: "Default" },
        ),
        slider("subtitles.scale", "Size", "", subtitles.scale, (25.0, 400.0, 5.0), percent(subtitles.scale)),
        swatches("subtitles.color", "Text colour", TEXT_COLORS, &subtitles.color),
        swatches("subtitles.outline_color", "Outline colour", OUTLINE_COLORS, &subtitles.outline_color),
        slider(
            "subtitles.outline_size",
            "Outline width",
            "",
            subtitles.outline_size,
            (0.0, 10.0, 0.5),
            number(subtitles.outline_size),
        ),
        switch("subtitles.background", "Background box", "A dark box behind the text", subtitles.background),
        slider(
            "subtitles.position",
            "Position",
            "100 is the bottom of the picture",
            subtitles.position as f64,
            (0.0, 150.0, 1.0),
            subtitles.position.to_string(),
        ),
        slider(
            "subtitles.delay",
            "Subtitle delay",
            "Positive values show subtitles later",
            subtitles.delay,
            (-10.0, 10.0, 0.1),
            signed(subtitles.delay, 1, " s"),
        ),
    ]
}

fn interface(config: &Config) -> Vec<Row> {
    let interface = &config.interface;
    let hide_delay = interface.hide_delay_ms as f64 / 1000.0;
    vec![
        slider(
            "interface.hide_delay",
            "Hide controls after",
            "While the video plays and the pointer rests",
            hide_delay,
            (1.0, 10.0, 0.5),
            seconds(hide_delay),
        ),
        switch("interface.animations", "Animations", "Fades and motion in the interface", interface.animations),
        switch(
            "interface.show_remaining",
            "Show remaining time",
            "Instead of the total length",
            interface.show_remaining,
        ),
        switch("interface.hide_cursor", "Hide the pointer during playback", "", interface.hide_cursor),
        switch("interface.click_to_pause", "Click the video to play or pause", "", interface.click_to_pause),
        switch(
            "interface.double_click_fullscreen",
            "Double-click for full screen",
            "",
            interface.double_click_fullscreen,
        ),
        switch("interface.wheel_volume", "Mouse wheel changes the volume", "", interface.wheel_volume),
        switch(
            "interface.compact_on_top",
            "Keep the mini view on top",
            "Above other windows",
            interface.compact_on_top,
        ),
        switch("interface.show_recent", "Show recent files", "On the start page", interface.show_recent),
    ]
}

fn shortcuts(config: &Config) -> Vec<Row> {
    let (keymap, _) = Keymap::new(&config.shortcuts);
    let mut rows =
        vec![row("shortcuts.reset", "Reset shortcuts", "Restore the default keys", Control::Button("Reset"))];
    rows.extend(
        Action::ALL
            .into_iter()
            .map(|action| row(&shortcut_key(action), action.label(), "", Control::Shortcut(keymap.keys_for(action)))),
    );
    rows
}

fn privacy(config: &Config) -> Vec<Row> {
    vec![
        switch(
            "privacy.history",
            "Remember what you watch",
            "Recent files and resume positions, kept on this device",
            config.privacy.history,
        ),
        row(
            "privacy.clear_history",
            "Clear history",
            "Forget recent files and resume positions",
            Control::Button("Clear"),
        ),
        row(
            "privacy.clear_positions",
            "Forget resume positions",
            "Files will play from the beginning",
            Control::Button("Forget"),
        ),
        row("privacy.telemetry", "Telemetry", "", Control::Info("None. Irys never sends anything anywhere.".into())),
    ]
}

fn about(context: &Context) -> Vec<Row> {
    let known = |text: &str| if text.is_empty() { "Unknown".to_owned() } else { text.to_owned() };
    vec![
        row("about.hero", "Irys Player", "Cinema. Simplified.", Control::Hero),
        row("about.version", "Version", "", Control::Info(env!("CARGO_PKG_VERSION").into())),
        row("about.mpv", "libmpv", "", Control::Info(known(&context.mpv_version))),
        row("about.ffmpeg", "FFmpeg", "", Control::Info(known(&context.ffmpeg_version))),
        row("about.license", "License", "", Control::Info("GNU General Public License v3.0 or later".into())),
        row("about.source", "Source code", "", Control::Info(env!("CARGO_PKG_REPOSITORY").into())),
        row("about.config", "Settings file", "", Control::Info(known(&context.config_file))),
    ]
}

/// The settings key of an action's shortcut row.
pub fn shortcut_key(action: Action) -> String {
    format!("shortcut.{}", action.id())
}

/// The action a shortcut row's key belongs to.
pub fn shortcut_action(key: &str) -> Option<Action> {
    key.strip_prefix("shortcut.").and_then(Action::from_id)
}

/// Apply a change from the settings window. Returns what else has to happen,
/// or `None` when the key or value is not recognised.
pub fn apply(config: &mut Config, key: &str, value: Value, context: &Context) -> Option<Effect> {
    if !set(config, key, value, context)? {
        return Some(Effect::None);
    }
    config.validate();
    Some(effect(key, config))
}

/// Give `action` the single key `combo`, or no key at all. The key is taken
/// away from any other action the settings file gave it to.
pub fn assign_shortcut(config: &mut Config, action: Action, combo: Option<KeyCombo>) {
    if let Some(combo) = combo {
        for (id, keys) in config.shortcuts.iter_mut() {
            if id != action.id() {
                keys.retain(|key| KeyCombo::parse(key) != Some(combo));
            }
        }
    }
    let keys = combo.map(|combo| vec![combo.to_string()]).unwrap_or_default();
    config.shortcuts.insert(action.id().to_owned(), keys);
}

/// Change the setting behind `key`. `Some(false)` means nothing changed;
/// `None` that the key or value does not fit.
fn set(config: &mut Config, key: &str, value: Value, context: &Context) -> Option<bool> {
    use Value::{Bool, Index, Number, Pressed, Text};

    fn pick<T: Copy>(table: &[(&str, T)], index: usize) -> Option<T> {
        table.get(index).map(|(_, value)| *value)
    }

    match (key, value) {
        ("general.theme", Index(i)) => config.general.theme = pick(THEMES, i)?,
        ("interface.accent", Index(i)) => config.interface.accent = ACCENTS.get(i)?.2,
        ("general.custom_title_bar", Bool(on)) => config.general.custom_title_bar = on,
        ("general.single_instance", Bool(on)) => config.general.single_instance = on,
        ("general.remember_window", Bool(on)) => config.general.remember_window = on,
        ("general.reset", Pressed) => *config = Config::default(),

        ("playback.resume", Bool(on)) => config.playback.resume = on,
        ("playback.autoplay", Bool(on)) => config.playback.autoplay = on,
        ("playback.autoplay_next", Bool(on)) => config.playback.autoplay_next = on,
        ("playback.repeat", Index(i)) => config.playback.repeat = pick(REPEATS, i)?,
        ("playback.default_speed", Index(i)) => match SPEEDS.get(i) {
            Some(speed) => config.playback.default_speed = *speed,
            // The extra entry for an unlisted speed: nothing to change.
            None => return Some(false),
        },
        ("playback.remember_speed", Bool(on)) => config.playback.remember_speed = on,
        ("playback.seek_short", Number(n)) => config.playback.seek_short = n,
        ("playback.seek_long", Number(n)) => config.playback.seek_long = n,

        ("video.hardware_decoding", Index(i)) => config.video.hardware_decoding = pick(DECODERS, i)?,
        ("video.quality", Index(i)) => config.video.quality = pick(QUALITIES, i)?,
        ("video.scaling", Index(i)) => config.video.scaling = pick(SCALINGS, i)?,
        ("video.aspect", Index(i)) => match ASPECTS.get(i) {
            Some((_, aspect)) => config.video.aspect = (*aspect).to_owned(),
            None => return Some(false),
        },
        ("video.brightness", Number(n)) => config.video.brightness = n.round() as i64,
        ("video.contrast", Number(n)) => config.video.contrast = n.round() as i64,
        ("video.saturation", Number(n)) => config.video.saturation = n.round() as i64,
        ("video.deband", Bool(on)) => config.video.deband = on,

        ("audio.device", Index(0)) => config.audio.device = "auto".into(),
        ("audio.device", Index(i)) => match context.audio_devices.get(i - 1) {
            Some((name, _)) => config.audio.device = name.clone(),
            None => return Some(false),
        },
        ("audio.remember_volume", Bool(on)) => config.audio.remember_volume = on,
        ("audio.volume", Number(n)) => config.audio.volume = n.round(),
        ("audio.languages", Text(text)) => config.audio.languages = text,
        ("audio.delay", Number(n)) => config.audio.delay = round_to(n, 0.05),

        ("subtitles.enabled", Bool(on)) => config.subtitles.enabled = on,
        ("subtitles.auto_load", Bool(on)) => config.subtitles.auto_load = on,
        ("subtitles.languages", Text(text)) => config.subtitles.languages = text,
        ("subtitles.encoding", Index(i)) => match ENCODINGS.get(i) {
            Some((_, encoding)) => config.subtitles.encoding = (*encoding).to_owned(),
            None => return Some(false),
        },
        ("subtitles.font", Text(text)) => config.subtitles.font = text.trim().to_owned(),
        ("subtitles.scale", Number(n)) => config.subtitles.scale = n.round(),
        ("subtitles.color", Index(i)) => config.subtitles.color = TEXT_COLORS.get(i)?.1.to_owned(),
        ("subtitles.outline_color", Index(i)) => config.subtitles.outline_color = OUTLINE_COLORS.get(i)?.1.to_owned(),
        ("subtitles.outline_size", Number(n)) => config.subtitles.outline_size = round_to(n, 0.5),
        ("subtitles.background", Bool(on)) => config.subtitles.background = on,
        ("subtitles.position", Number(n)) => config.subtitles.position = n.round() as i64,
        ("subtitles.delay", Number(n)) => config.subtitles.delay = round_to(n, 0.1),

        ("interface.hide_delay", Number(n)) => config.interface.hide_delay_ms = (round_to(n, 0.5) * 1000.0) as u64,
        ("interface.animations", Bool(on)) => config.interface.animations = on,
        ("interface.show_remaining", Bool(on)) => config.interface.show_remaining = on,
        ("interface.hide_cursor", Bool(on)) => config.interface.hide_cursor = on,
        ("interface.click_to_pause", Bool(on)) => config.interface.click_to_pause = on,
        ("interface.double_click_fullscreen", Bool(on)) => config.interface.double_click_fullscreen = on,
        ("interface.wheel_volume", Bool(on)) => config.interface.wheel_volume = on,
        ("interface.compact_on_top", Bool(on)) => config.interface.compact_on_top = on,
        ("interface.show_recent", Bool(on)) => config.interface.show_recent = on,

        ("shortcuts.reset", Pressed) => config.shortcuts.clear(),

        ("privacy.history", Bool(on)) => config.privacy.history = on,
        // Buttons whose work happens outside the settings.
        ("privacy.clear_history" | "privacy.clear_positions", Pressed) => {}

        _ => return None,
    }
    Some(true)
}

/// What else has to happen once `key` changed.
fn effect(key: &str, config: &Config) -> Effect {
    let player = |name: &'static str, value: String| Effect::Player(vec![(name, value)]);
    match key {
        "general.theme" | "general.custom_title_bar" => Effect::Interface,
        "general.reset" => Effect::ResetAll,
        "playback.repeat" => Effect::Repeat,
        "playback.default_speed" => player("speed", config.playback.default_speed.to_string()),
        "video.hardware_decoding" => player("hwdec", config.video.hardware_decoding.mpv_value().into()),
        "audio.device" => player("audio-device", config.audio.device.clone()),
        "audio.languages" => player("alang", config.audio.languages.clone()),
        "audio.delay" => player("audio-delay", config.audio.delay.to_string()),
        "subtitles.enabled" => player("sid", if config.subtitles.enabled { "auto" } else { "no" }.into()),
        "subtitles.auto_load" => player("sub-auto", if config.subtitles.auto_load { "fuzzy" } else { "no" }.into()),
        "subtitles.languages" => player("slang", config.subtitles.languages.clone()),
        "subtitles.encoding" => player("sub-codepage", config.subtitles.encoding.clone()),
        "subtitles.delay" => player("sub-delay", config.subtitles.delay.to_string()),
        "shortcuts.reset" => Effect::Shortcuts,
        "privacy.history" => Effect::History,
        "privacy.clear_history" => Effect::ClearHistory,
        "privacy.clear_positions" => Effect::ClearPositions,
        _ if key.starts_with("video.") => Effect::Player(config.video_options()),
        _ if key.starts_with("subtitles.") => Effect::Player(config.subtitle_style_options()),
        _ if key.starts_with("interface.") => Effect::Interface,
        _ => Effect::None,
    }
}

fn round_to(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

fn speed_label(speed: f64) -> String {
    if (speed - 1.0).abs() < 0.001 { "Normal".into() } else { format!("{}×", number(speed)) }
}

/// `2.5` → `2.5`, `3.0` → `3`.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn seconds(value: f64) -> String {
    format!("{} s", number(value))
}

fn percent(value: f64) -> String {
    format!("{value:.0}%")
}

/// A value with an explicit sign, such as `+0.25 s`, `-10` or `0`.
fn signed(value: f64, decimals: usize, unit: &str) -> String {
    let rounded = format!("{:.*}", decimals, value.abs());
    let zero = rounded.chars().all(|c| c == '0' || c == '.');
    let sign = if zero {
        ""
    } else if value > 0.0 {
        "+"
    } else {
        "-"
    };
    format!("{sign}{rounded}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        Context {
            audio_devices: vec![("pulse/speakers".into(), "Speakers".into()), ("pulse/hdmi".into(), "HDMI".into())],
            ..Context::default()
        }
    }

    fn find<'a>(rows: &'a [Row], key: &str) -> &'a Row {
        rows.iter().find(|row| row.key == key).unwrap_or_else(|| panic!("no row {key}"))
    }

    #[test]
    fn every_section_has_rows_with_unique_keys() {
        let config = Config::default();
        for section in Section::ALL {
            let rows = rows(section, &config, &context());
            assert!(!rows.is_empty(), "{section:?}");
            let mut keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), rows.len(), "duplicate keys in {section:?}");
        }
    }

    #[test]
    fn every_editable_row_accepts_its_own_kind_of_value() {
        let context = context();
        for section in Section::ALL {
            for row in rows(section, &Config::default(), &context) {
                let value = match &row.control {
                    Control::Switch(on) => Value::Bool(!on),
                    Control::Choice { .. } | Control::Swatches { .. } => Value::Index(1),
                    Control::Slider { min, .. } => Value::Number(*min),
                    Control::Text { .. } => Value::Text("en".into()),
                    Control::Button(_) => Value::Pressed,
                    Control::Header | Control::Hero | Control::Info(_) | Control::Shortcut(_) => continue,
                };
                let mut config = Config::default();
                assert!(apply(&mut config, &row.key, value, &context).is_some(), "{} was not applied", row.key);
            }
        }
    }

    #[test]
    fn choices_update_the_config_and_report_effects() {
        let mut config = Config::default();
        let context = context();
        assert_eq!(apply(&mut config, "general.theme", Value::Index(1), &context), Some(Effect::Interface));
        assert_eq!(config.general.theme, ThemeMode::Light);
        assert_eq!(apply(&mut config, "playback.repeat", Value::Index(2), &context), Some(Effect::Repeat));
        assert_eq!(config.playback.repeat, Repeat::All);
        assert_eq!(
            apply(&mut config, "audio.device", Value::Index(2), &context),
            Some(Effect::Player(vec![("audio-device", "pulse/hdmi".into())]))
        );
        assert_eq!(config.audio.device, "pulse/hdmi");
        assert_eq!(
            apply(&mut config, "audio.device", Value::Index(0), &context).unwrap(),
            Effect::Player(vec![("audio-device", "auto".into())])
        );
        // Out-of-range choices are refused.
        assert_eq!(apply(&mut config, "video.quality", Value::Index(9), &context), None);
        assert_eq!(apply(&mut config, "no.such.key", Value::Bool(true), &context), None);
    }

    #[test]
    fn video_changes_are_applied_to_the_player() {
        let mut config = Config::default();
        let Some(Effect::Player(options)) = apply(&mut config, "video.brightness", Value::Number(12.4), &context())
        else {
            panic!("expected player options");
        };
        assert_eq!(config.video.brightness, 12);
        assert!(options.contains(&("brightness", "12".into())));
    }

    #[test]
    fn values_are_validated() {
        let mut config = Config::default();
        let context = context();
        apply(&mut config, "audio.languages", Value::Text(" en , si ,;drop".into()), &context);
        assert_eq!(config.audio.languages, "en,si");
        apply(&mut config, "subtitles.scale", Value::Number(1000.0), &context);
        assert_eq!(config.subtitles.scale, 400.0);
        apply(&mut config, "interface.hide_delay", Value::Number(2.26), &context);
        assert_eq!(config.interface.hide_delay_ms, 2500);
    }

    #[test]
    fn unlisted_values_stay_selectable() {
        let mut config = Config::default();
        config.playback.default_speed = 1.1;
        config.video.aspect = "1.85:1".into();
        let playback = rows(Section::Playback, &config, &context());
        let Control::Choice { options, selected } = &find(&playback, "playback.default_speed").control else {
            panic!("speed is a choice");
        };
        assert_eq!(options[*selected], "1.1×");
        // Picking the extra entry changes nothing.
        assert_eq!(
            apply(&mut config, "playback.default_speed", Value::Index(*selected), &context()),
            Some(Effect::None)
        );
        assert_eq!(config.playback.default_speed, 1.1);
        let video = rows(Section::Video, &config, &context());
        let Control::Choice { options, selected } = &find(&video, "video.aspect").control else {
            panic!("aspect is a choice");
        };
        assert_eq!(options[*selected], "1.85:1");
    }

    #[test]
    fn missing_audio_device_is_shown() {
        let mut config = Config::default();
        config.audio.device = "alsa/usb".into();
        let rows = rows(Section::Audio, &config, &context());
        let Control::Choice { options, selected } = &find(&rows, "audio.device").control else {
            panic!("device is a choice");
        };
        assert_eq!(options[*selected], "alsa/usb (not connected)");
    }

    #[test]
    fn remembered_volume_disables_the_start_volume() {
        let mut config = Config::default();
        config.audio.remember_volume = true;
        assert!(!find(&rows(Section::Audio, &config, &context()), "audio.volume").enabled);
        config.audio.remember_volume = false;
        assert!(find(&rows(Section::Audio, &config, &context()), "audio.volume").enabled);
    }

    #[test]
    fn shortcuts_move_between_actions() {
        let mut config = Config::default();
        let space = KeyCombo::parse("Space");
        assign_shortcut(&mut config, Action::Screenshot, space);
        let (keymap, problems) = Keymap::new(&config.shortcuts);
        assert!(problems.is_empty());
        assert_eq!(keymap.keys_for(Action::Screenshot), vec!["Space".to_owned()]);
        assert!(!keymap.keys_for(Action::PlayPause).contains(&"Space".to_owned()));

        // Giving it to another overridden action takes it from the first.
        assign_shortcut(&mut config, Action::ToggleMute, space);
        assert_eq!(config.shortcuts["screenshot"], Vec::<String>::new());
        assign_shortcut(&mut config, Action::ToggleMute, None);
        let (keymap, _) = Keymap::new(&config.shortcuts);
        assert!(keymap.keys_for(Action::ToggleMute).is_empty());

        assert_eq!(apply(&mut config, "shortcuts.reset", Value::Pressed, &context()), Some(Effect::Shortcuts));
        assert!(config.shortcuts.is_empty());
        assert_eq!(shortcut_action(&shortcut_key(Action::Quit)), Some(Action::Quit));
    }

    #[test]
    fn reset_restores_defaults() {
        let mut config = Config::default();
        config.subtitles.scale = 150.0;
        config.general.theme = ThemeMode::Light;
        assert_eq!(apply(&mut config, "general.reset", Value::Pressed, &context()), Some(Effect::ResetAll));
        assert_eq!(config, Config::default());
    }

    #[test]
    fn formats_values() {
        assert_eq!(seconds(5.0), "5 s");
        assert_eq!(seconds(2.5), "2.5 s");
        assert_eq!(signed(0.25, 2, " s"), "+0.25 s");
        assert_eq!(signed(-0.1, 1, " s"), "-0.1 s");
        assert_eq!(signed(-0.0001, 2, " s"), "0.00 s");
        assert_eq!(signed(-10.0, 0, ""), "-10");
        assert_eq!(percent(100.0), "100%");
        assert_eq!(speed_label(1.0), "Normal");
        assert_eq!(speed_label(0.75), "0.75×");
    }
}
