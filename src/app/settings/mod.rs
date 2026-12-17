//! The settings window: shows the catalog's rows for the chosen section and
//! applies every change at once. The settings file is written shortly after
//! the last change.

mod catalog;

use std::rc::Rc;
use std::time::Duration;

use slint::platform::Key;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::{App, open_history, query, with_app};
use crate::history::History;
use crate::playlist::Repeat;
use crate::ui::shortcuts::{Action, KeyCombo, Keymap};
use crate::{Icons, Prefs, SettingRow, SettingSection, SettingsWindow};
use catalog::{Context, Control, Effect, Section, Value};

/// How long after the last change the settings file is written.
const SAVE_DELAY: Duration = Duration::from_millis(600);
/// How long confirmations stay visible.
const NOTICE_TIME: Duration = Duration::from_secs(4);

pub(super) struct SettingsUi {
    window: SettingsWindow,
    rows: Rc<VecModel<SettingRow>>,
    /// The rows as last shown, to update only what changed.
    shown: Vec<catalog::Row>,
    section: Section,
    /// The action whose shortcut is being recorded.
    recording: Option<Action>,
    /// Text typed into a field (setting key, text) and not applied yet.
    draft: Option<(String, String)>,
    notice_serial: u64,
}

impl App {
    pub(super) fn open_settings(&mut self) {
        if self.settings.is_none() {
            match create_window() {
                Ok(ui) => self.settings = Some(ui),
                Err(error) => {
                    tracing::error!(%error, "could not open the settings window");
                    return;
                }
            }
            self.fetch_versions();
        }
        self.apply_settings_theme();
        if let Some(ui) = &self.settings {
            ui.window.invoke_reset_focus();
        }
        self.refresh_settings(true);
        let Some(ui) = &self.settings else { return };
        if let Err(error) = ui.window.show() {
            tracing::error!(%error, "could not show the settings window");
            return;
        }
        ui.window.window().with_winit_window(|window| {
            window.set_minimized(false);
            window.focus_window();
        });
    }

    pub(super) fn close_settings(&mut self) {
        self.apply_settings_draft();
        if let Some(ui) = &mut self.settings {
            ui.recording = None;
            let _ = ui.window.hide();
        }
    }

    /// Apply text that was typed into a field but not confirmed, as the
    /// field's row is about to go.
    fn apply_settings_draft(&mut self) {
        if let Some((key, text)) = self.settings.as_mut().and_then(|ui| ui.draft.take()) {
            self.change_setting(&key, Value::Text(text));
        }
    }

    /// Apply the theme to the settings window, if it exists.
    pub(super) fn apply_settings_theme(&self) {
        if let Some(ui) = &self.settings {
            super::view::apply_theme(&ui.window.global::<crate::Theme>(), &self.config, self.system_dark);
        }
    }

    /// Write the settings file if something changed since the last write.
    pub(super) fn save_config(&mut self) {
        if !self.config_dirty {
            return;
        }
        let Some(paths) = &self.paths else { return };
        match self.config.save(&paths.config_file) {
            Ok(()) => self.config_dirty = false,
            Err(error) => {
                tracing::warn!(%error, "could not save the settings");
                self.settings_notice("Could not save the settings.");
            }
        }
    }

    fn schedule_config_save(&mut self) {
        self.config_dirty = true;
        self.save_timer.start(slint::TimerMode::SingleShot, SAVE_DELAY, || with_app(App::save_config));
    }

    fn select_settings_section(&mut self, index: i32) {
        let Some(section) = usize::try_from(index).ok().and_then(|index| Section::ALL.get(index)).copied() else {
            return;
        };
        self.apply_settings_draft();
        if let Some(ui) = &mut self.settings {
            ui.section = section;
            ui.recording = None;
        }
        self.refresh_settings(true);
    }

    fn settings_context(&self) -> Context {
        let (mpv_version, ffmpeg_version) = self.versions.clone();
        Context {
            audio_devices: self
                .state
                .audio_devices
                .iter()
                .filter(|device| device.name != "auto")
                .map(|device| (device.name.clone(), device.description.clone()))
                .collect(),
            mpv_version,
            ffmpeg_version,
            config_file: self.paths.as_ref().map(|paths| paths.config_file.display().to_string()).unwrap_or_default(),
        }
    }

    /// Show the rows of the current section. With `reset`, the list is
    /// rebuilt; otherwise only changed rows are replaced, so a slider being
    /// dragged keeps its state.
    pub(super) fn refresh_settings(&mut self, reset: bool) {
        let context = self.settings_context();
        let Some(ui) = &mut self.settings else { return };
        let rows = catalog::rows(ui.section, &self.config, &context);
        let prefs = ui.window.global::<Prefs>();
        let current = Section::ALL.iter().position(|section| *section == ui.section).unwrap_or(0);
        prefs.set_current(current as i32);
        prefs.set_title(ui.section.title().into());
        prefs.set_recording(ui.recording.map(catalog::shortcut_key).unwrap_or_default().into());
        if reset || rows.len() != ui.shown.len() {
            ui.rows.set_vec(rows.iter().map(to_slint).collect::<Vec<_>>());
        } else {
            for (index, (new, old)) in rows.iter().zip(&ui.shown).enumerate() {
                if new != old {
                    ui.rows.set_row_data(index, to_slint(new));
                }
            }
        }
        ui.shown = rows;
    }

    fn change_setting(&mut self, key: &str, value: Value) {
        let text = matches!(value, Value::Text(_));
        let context = self.settings_context();
        let Some(effect) = catalog::apply(&mut self.config, key, value, &context) else {
            tracing::warn!(key, "ignoring an unknown setting");
            return;
        };
        if let Some(ui) = &mut self.settings
            && (effect == Effect::ResetAll || text && ui.draft.as_ref().is_some_and(|(draft, _)| draft == key))
        {
            // The typed text has been applied now, or is reset with the rest.
            ui.draft = None;
        }
        self.apply_effect(effect);
        self.schedule_config_save();
        // Rows are updated in place, even after "Reset all", so the
        // control with the keyboard focus stays.
        self.refresh_settings(false);
    }

    fn apply_effect(&mut self, effect: Effect) {
        match effect {
            Effect::None => {}
            Effect::Interface => self.apply_settings(),
            Effect::Player(options) => {
                for (name, value) in options {
                    self.engine.set_property(name, value);
                }
            }
            Effect::Repeat => self.apply_repeat(),
            Effect::Shortcuts => self.rebuild_keymap(),
            Effect::History => self.history_setting_changed(),
            Effect::ClearHistory => self.clear_history(false),
            Effect::ClearPositions => self.clear_history(true),
            Effect::ResetAll => {
                // Everything that can change while playing, except the
                // current volume, speed and pause state.
                let keep = ["pause", "volume", "speed", "sid"];
                for (name, value) in self.config.mpv_options() {
                    if !keep.contains(&name.as_str()) {
                        self.engine.set_property(&name, value);
                    }
                }
                self.apply_repeat();
                self.rebuild_keymap();
                self.history_setting_changed();
                self.settings_notice("Settings restored to their defaults.");
            }
        }
    }

    fn apply_repeat(&mut self) {
        let repeat = self.config.playback.repeat;
        self.playlist.set_repeat(repeat);
        self.engine.set_loop_file(repeat == Repeat::One);
        self.push_playlist();
    }

    fn rebuild_keymap(&mut self) {
        let (keymap, problems) = Keymap::new(&self.config.shortcuts);
        for problem in problems {
            tracing::warn!("{problem}");
        }
        self.keymap = keymap;
        self.apply_settings();
    }

    fn history_setting_changed(&mut self) {
        if !self.config.privacy.history {
            self.history = None;
        } else if self.history.is_none() {
            self.history = open_history(&self.config, self.paths.as_ref());
        }
        self.apply_settings();
        self.refresh_recent();
    }

    /// Clear the history file, even while history is turned off.
    fn clear_history(&mut self, positions_only: bool) {
        let opened;
        let history = match &self.history {
            Some(history) => history,
            None => {
                let path = self.paths.as_ref().map(|paths| paths.history_file.clone());
                opened = path.filter(|path| path.exists()).and_then(|path| History::open(&path).ok());
                match &opened {
                    Some(history) => history,
                    None => {
                        self.settings_notice("There is no history to clear.");
                        return;
                    }
                }
            }
        };
        let result = if positions_only { history.clear_positions() } else { history.clear() };
        match result {
            Ok(()) if positions_only => self.settings_notice("Resume positions forgotten."),
            Ok(()) => self.settings_notice("History cleared."),
            Err(error) => {
                tracing::warn!(%error, "could not clear the history");
                self.settings_notice("Could not clear the history.");
            }
        }
        self.refresh_recent();
    }

    fn settings_notice(&mut self, text: &str) {
        let Some(ui) = &mut self.settings else { return };
        ui.notice_serial += 1;
        let serial = ui.notice_serial;
        ui.window.global::<Prefs>().set_notice(text.into());
        slint::Timer::single_shot(NOTICE_TIME, move || {
            with_app(move |app| {
                if let Some(ui) = &app.settings
                    && ui.notice_serial == serial
                {
                    ui.window.global::<Prefs>().set_notice(SharedString::new());
                }
            });
        });
    }

    fn record_shortcut(&mut self, key: &str) {
        let Some(action) = catalog::shortcut_action(key) else { return };
        if let Some(ui) = &mut self.settings {
            ui.recording = if ui.recording == Some(action) { None } else { Some(action) };
        }
        self.refresh_settings(false);
    }

    /// A key pressed in the settings window while a shortcut is recorded.
    fn recorded_key(&mut self, text: &str, ctrl: bool, shift: bool, alt: bool, meta: bool) -> bool {
        let Some(action) = self.settings.as_ref().and_then(|ui| ui.recording) else { return false };
        let Some(combo) = KeyCombo::from_event(text, ctrl, shift, alt, meta) else { return true };
        if is_modifier(combo.key) {
            // Wait for the key that goes with the modifiers.
            return true;
        }
        if let Some(ui) = &mut self.settings {
            ui.recording = None;
        }
        let plain = !(ctrl || shift || alt || meta);
        if plain && combo.key == char::from(Key::Escape) {
            self.refresh_settings(false);
            return true;
        }
        let cleared = plain && (combo.key == char::from(Key::Backspace) || combo.key == char::from(Key::Delete));
        catalog::assign_shortcut(&mut self.config, action, if cleared { None } else { Some(combo) });
        self.rebuild_keymap();
        self.schedule_config_save();
        self.refresh_settings(false);
        true
    }

    /// Ask libmpv for its version and FFmpeg's on a helper thread.
    fn fetch_versions(&self) {
        if !self.versions.0.is_empty() {
            return;
        }
        let mpv = self.engine.mpv().clone();
        let spawned = std::thread::Builder::new().name("versions".into()).spawn(move || {
            let mpv_version = mpv.get_string("mpv-version").unwrap_or_default();
            let ffmpeg_version = mpv.get_string("ffmpeg-version").unwrap_or_default();
            let _ = slint::invoke_from_event_loop(move || {
                with_app(move |app| {
                    app.versions = (mpv_version, ffmpeg_version);
                    app.refresh_settings(false);
                });
            });
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start the version lookup");
        }
    }
}

fn create_window() -> Result<SettingsUi, slint::PlatformError> {
    let window = SettingsWindow::new()?;
    let prefs = window.global::<Prefs>();
    let icons = window.global::<Icons>();
    let sections: Vec<SettingSection> = Section::ALL
        .iter()
        .map(|section| SettingSection { title: section.title().into(), icon: section_icon(&icons, *section) })
        .collect();
    prefs.set_sections(ModelRc::new(VecModel::from(sections)));
    let rows = Rc::new(VecModel::default());
    prefs.set_rows(ModelRc::from(rows.clone()));

    prefs.on_select(|index| with_app(move |app| app.select_settings_section(index)));
    prefs.on_set_bool(|key, on| with_app(move |app| app.change_setting(&key, Value::Bool(on))));
    prefs.on_set_choice(|key, index| {
        let Ok(index) = usize::try_from(index) else { return };
        with_app(move |app| app.change_setting(&key, Value::Index(index)));
    });
    prefs.on_set_number(|key, value| with_app(move |app| app.change_setting(&key, Value::Number(f64::from(value)))));
    prefs.on_set_text(|key, text| with_app(move |app| app.change_setting(&key, Value::Text(text.into()))));
    prefs.on_draft(|key, text| {
        with_app(move |app| {
            if let Some(ui) = &mut app.settings {
                ui.draft = Some((key.into(), text.into()));
            }
        });
    });
    prefs.on_press(|key| with_app(move |app| app.change_setting(&key, Value::Pressed)));
    prefs.on_record(|key| with_app(move |app| app.record_shortcut(&key)));
    prefs.on_key_pressed(|text, ctrl, shift, alt, meta| {
        query(false, move |app| app.recorded_key(&text, ctrl, shift, alt, meta))
    });
    prefs.on_close(|| with_app(App::close_settings));
    window.window().on_close_requested(|| {
        with_app(|app| {
            app.apply_settings_draft();
            if let Some(ui) = &mut app.settings {
                ui.recording = None;
            }
        });
        slint::CloseRequestResponse::HideWindow
    });

    Ok(SettingsUi {
        window,
        rows,
        shown: Vec::new(),
        section: Section::General,
        recording: None,
        draft: None,
        notice_serial: 0,
    })
}

fn section_icon(icons: &Icons<'_>, section: Section) -> slint::Image {
    match section {
        Section::General => icons.get_settings(),
        Section::Playback => icons.get_play_circle(),
        Section::Video => icons.get_video(),
        Section::Audio => icons.get_speaker_2(),
        Section::Subtitles => icons.get_subtitles(),
        Section::Interface => icons.get_paint_brush(),
        Section::Shortcuts => icons.get_keyboard(),
        Section::Privacy => icons.get_shield(),
        Section::About => icons.get_info(),
    }
}

fn to_slint(row: &catalog::Row) -> SettingRow {
    let strings =
        |items: &[String]| ModelRc::new(VecModel::from(items.iter().map(SharedString::from).collect::<Vec<_>>()));
    let mut out = SettingRow {
        key: row.key.as_str().into(),
        label: row.label.as_str().into(),
        detail: row.detail.as_str().into(),
        enabled: row.enabled,
        ..SettingRow::default()
    };
    let kind = match &row.control {
        Control::Header => "header",
        Control::Hero => "hero",
        Control::Switch(on) => {
            out.checked = *on;
            "switch"
        }
        Control::Choice { options, selected } => {
            out.options = strings(options);
            out.index = *selected as i32;
            "choice"
        }
        Control::Slider { value, min, max, step, text } => {
            out.value = *value as f32;
            out.minimum = *min as f32;
            out.maximum = *max as f32;
            out.step = *step as f32;
            out.text = text.as_str().into();
            "slider"
        }
        Control::Text { value, placeholder } => {
            out.text = value.as_str().into();
            out.placeholder = (*placeholder).into();
            "text"
        }
        Control::Swatches { colors, names, selected } => {
            let colors: Vec<slint::Color> = colors.iter().map(|hex| parse_color(hex)).collect();
            out.swatches = ModelRc::new(VecModel::from(colors));
            out.options = strings(&names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>());
            out.index = selected.map_or(-1, |index| index as i32);
            "swatches"
        }
        Control::Button(text) => {
            out.text = (*text).into();
            "button"
        }
        Control::Shortcut(keys) => {
            out.options = strings(keys);
            "shortcut"
        }
        Control::Info(text) => {
            out.text = text.as_str().into();
            "info"
        }
    };
    out.kind = kind.into();
    out
}

/// `#RRGGBB` → colour; anything else is black.
fn parse_color(hex: &str) -> slint::Color {
    let value = hex.strip_prefix('#').and_then(|hex| u32::from_str_radix(hex.get(..6)?, 16).ok()).unwrap_or(0);
    slint::Color::from_rgb_u8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

fn is_modifier(key: char) -> bool {
    [Key::Shift, Key::ShiftR, Key::Control, Key::ControlR, Key::Alt, Key::AltGr, Key::Meta, Key::MetaR, Key::CapsLock]
        .into_iter()
        .any(|modifier| char::from(modifier) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors() {
        assert_eq!(parse_color("#3B82F6"), slint::Color::from_rgb_u8(0x3B, 0x82, 0xF6));
        assert_eq!(parse_color("nonsense"), slint::Color::from_rgb_u8(0, 0, 0));
    }

    #[test]
    fn modifiers_alone_are_not_shortcuts() {
        assert!(is_modifier(char::from(Key::Control)));
        assert!(!is_modifier('a'));
    }
}
