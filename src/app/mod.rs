//! The application controller.
//!
//! [`App`] owns the playback engine, the playback state, the playlist, the
//! settings and the history. It lives on the UI thread. Slint callbacks,
//! timers, window events and engine events all reach it through
//! [`with_app`]. The UI holds no playback logic: it draws the globals this
//! module fills and reports what the user asked for.

mod actions;
mod controls;
mod dialogs;
mod info;
mod library;
mod seeking;
mod settings;
mod view;
mod window;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use slint::ComponentHandle;

use crate::AppWindow;
use crate::config::{Config, Paths};
use crate::history::{History, ResumePoint};
use crate::instance::{self, Claim, Endpoint};
use crate::keep_awake::KeepAwake;
use crate::media_controls::MediaControls;
use crate::player::engine::Engine;
use crate::player::events::{Observed, PlayerEvent};
use crate::player::media::Source;
use crate::player::state::{Changes, PlaybackState};
use crate::playlist::Playlist;
use crate::ui::shortcuts::Keymap;

use controls::NowPlaying;
use seeking::SeekQueue;
use window::UiState;

/// How often progress is written to the history while playing.
const PROGRESS_SAVE_INTERVAL: Duration = Duration::from_secs(5);

thread_local! {
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
}

/// Run `f` with the application. A call that arrives while the application
/// is already busy (a callback raised from inside another) runs on the next
/// turn of the event loop instead.
pub(crate) fn with_app(f: impl FnOnce(&mut App) + 'static) {
    let Some(cell) = APP.with(|slot| slot.borrow().clone()) else { return };
    match cell.try_borrow_mut() {
        Ok(mut app) => f(&mut app),
        Err(_) => slint::Timer::single_shot(Duration::ZERO, move || with_app(f)),
    }
}

/// Like [`with_app`], for callbacks that must return a value right away.
pub(crate) fn query<R>(fallback: R, f: impl FnOnce(&mut App) -> R) -> R {
    let Some(cell) = APP.with(|slot| slot.borrow().clone()) else { return fallback };
    match cell.try_borrow_mut() {
        Ok(mut app) => f(&mut app),
        Err(_) => fallback,
    }
}

/// Engine events arrive on the engine's thread; hand them to the UI thread.
fn post_events(events: Vec<PlayerEvent>) {
    let _ = slint::invoke_from_event_loop(move || with_app(move |app| app.on_player_events(events)));
}

pub struct App {
    window: AppWindow,
    engine: Engine,
    state: PlaybackState,
    playlist: Playlist,
    config: Config,
    paths: Option<Paths>,
    history: Option<History>,
    keymap: Keymap,
    ui: UiState,

    hide_timer: slint::Timer,
    click_timer: slint::Timer,
    drop_timer: slint::Timer,

    /// History key (path or redacted URL) of the file being played.
    current_key: Option<String>,
    /// A file was requested and has not finished loading yet.
    awaiting_load: bool,
    /// Whether the video renderer exists; libmpv needs it before loading.
    video_ready: bool,
    /// The window is closing: the renderer goes before libmpv stops, which
    /// ends a file without sound in an error that means nothing.
    quitting: bool,
    /// A load requested before the renderer existed.
    deferred_load: Option<(String, Option<f64>)>,
    /// Saved tracks and speed to restore once the file is loaded.
    pending_resume: Option<ResumePoint>,
    /// External subtitles to add once the file is loaded.
    pending_subtitles: Vec<String>,
    /// Seeks on their way to libmpv, which takes them one at a time.
    seeks: SeekQueue,
    last_progress_save: Instant,
    sub_scale: f64,
    /// When a single click toggled pause, so a double-click can undo it.
    click_toggled_at: Option<Instant>,
    wheel_accumulator: f32,
    pointer: Option<(f32, f32)>,
    dropped: Vec<PathBuf>,
    recent_keys: Vec<String>,
    osd_serial: i32,
    dialog_open: bool,
    /// Window size and position to restore when leaving the mini view.
    compact_restore: Option<window::Geometry>,
    /// Identifies the newest media information request.
    info_request: u64,
    /// Logical pixels of video hidden behind the control bar.
    controls_cover: f32,
    /// Last `sub-margin-y` sent to libmpv.
    sub_margin: Option<i64>,
    /// The settings window, once opened.
    settings: Option<settings::SettingsUi>,
    /// Writes the settings file shortly after the last change.
    save_timer: slint::Timer,
    /// The settings changed since they were last written.
    config_dirty: bool,
    /// libmpv's and FFmpeg's versions, for About.
    versions: (String, String),
    /// Whether the system prefers a dark theme, once known.
    system_dark: Option<bool>,
    media_controls: Option<MediaControls>,
    /// Keeps the screen on while a video plays.
    keep_awake: KeepAwake,
    now_playing: NowPlaying,
}

/// What to do at start-up, from the command line. When Irys is already
/// running this is handed to that instance instead.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    /// Paths or URLs to open.
    pub media: Vec<String>,
    /// Play from the beginning, not from where the media was left.
    pub no_resume: bool,
    pub fullscreen: bool,
    /// Open the settings window too.
    pub settings: bool,
    /// Start another instance even if one is running.
    #[serde(skip)]
    pub new_window: bool,
}

impl Launch {
    fn to_request(&self) -> Vec<u8> {
        toml::to_string(self).unwrap_or_default().into_bytes()
    }

    fn from_request(request: &[u8]) -> Option<Launch> {
        let text = std::str::from_utf8(request).ok()?;
        toml::from_str(text).map_err(|error| tracing::warn!(%error, "could not read another launch's request")).ok()
    }
}

/// Resolve paths against the current folder, so they name the same files
/// when handed to the running instance. Arguments that are not media are
/// dropped with a warning.
fn resolve_arguments(arguments: Vec<String>) -> Vec<String> {
    arguments
        .into_iter()
        .filter_map(|argument| match Source::parse(&argument) {
            Ok(source) => Some(source.target()),
            Err(error) => {
                tracing::warn!(%error, "ignoring a command-line argument");
                None
            }
        })
        .collect()
}

/// Hand the launch to a running instance, or become the one that serves
/// later launches.
fn claim_instance(config: &Config, paths: Option<&Paths>, launch: &Launch) -> Claim {
    if !config.general.single_instance || launch.new_window {
        return Claim::Alone;
    }
    match paths.and_then(|paths| paths.runtime_dir.as_deref()).and_then(Endpoint::new) {
        Some(endpoint) => instance::claim(&endpoint, &launch.to_request()),
        None => {
            tracing::info!("no runtime folder; every launch opens its own window");
            Claim::Alone
        }
    }
}

/// Start the application and run until the user quits.
pub fn run(mut launch: Launch) -> anyhow::Result<()> {
    let paths = Paths::detect();
    if paths.is_none() {
        tracing::warn!("no home directory found; settings and history will not be saved");
    }
    let config = paths.as_ref().map(|paths| Config::load(&paths.config_file)).unwrap_or_default();
    launch.media = resolve_arguments(launch.media);
    let server = match claim_instance(&config, paths.as_ref(), &launch) {
        Claim::Forwarded => {
            tracing::info!("handed over to the running Irys");
            return Ok(());
        }
        Claim::First(server) => Some(server),
        Claim::Alone => None,
    };
    let ui = paths.as_ref().map(|paths| UiState::load(&paths.state_file)).unwrap_or_default();

    let geometry = ui.window.filter(|_| config.general.remember_window);
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("femtovg".into())
        .require_opengl_with_version(3, 2)
        .with_winit_window_attributes_hook(move |attributes| {
            let attributes = window::identify(attributes);
            match geometry {
                Some(geometry) => geometry.apply(attributes),
                None => attributes,
            }
        })
        .select()?;

    let window = AppWindow::new()?;
    if let Some(geometry) = geometry {
        // Slint creates the window at the size the UI prefers unless the
        // application has set one, so the attributes above are not enough.
        window.window().set_size(geometry.size());
    }
    let engine = Engine::new(&mpv_options(&config, paths.as_ref(), &ui), Box::new(post_events))?;
    let history = open_history(&config, paths.as_ref());
    let (keymap, problems) = Keymap::new(&config.shortcuts);
    for problem in problems {
        tracing::warn!("settings: {problem}");
    }

    let mut playlist = Playlist::default();
    playlist.set_repeat(config.playback.repeat);
    let app = Rc::new(RefCell::new(App {
        window: window.clone_strong(),
        engine,
        state: PlaybackState::default(),
        playlist,
        sub_scale: config.subtitles.scale / 100.0,
        config,
        paths,
        history,
        keymap,
        ui,
        hide_timer: slint::Timer::default(),
        click_timer: slint::Timer::default(),
        drop_timer: slint::Timer::default(),
        current_key: None,
        awaiting_load: false,
        video_ready: false,
        quitting: false,
        deferred_load: None,
        pending_resume: None,
        pending_subtitles: Vec::new(),
        seeks: SeekQueue::default(),
        last_progress_save: Instant::now(),
        click_toggled_at: None,
        wheel_accumulator: 0.0,
        pointer: None,
        dropped: Vec::new(),
        recent_keys: Vec::new(),
        osd_serial: 0,
        dialog_open: false,
        compact_restore: None,
        info_request: 0,
        controls_cover: 0.0,
        sub_margin: None,
        settings: None,
        save_timer: slint::Timer::default(),
        config_dirty: false,
        versions: (String::new(), String::new()),
        system_dark: None,
        media_controls: None,
        keep_awake: KeepAwake::start(),
        now_playing: NowPlaying::default(),
    }));
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    view::connect(&window);
    window::install(&window, app.borrow().engine.mpv().clone(), geometry.is_some_and(|geometry| geometry.maximized))?;
    {
        let mut app = app.borrow_mut();
        app.apply_settings();
        app.refresh_recent();
        app.push_state(&Changes::all());
        app.open_arguments(launch.media, launch.no_resume);
    }
    if let Some(server) = server {
        server.serve(|request| {
            let Some(launch) = Launch::from_request(&request) else { return false };
            slint::invoke_from_event_loop(move || with_app(move |app| app.remote_launch(launch))).is_ok()
        });
    }

    window.show()?;
    app.borrow_mut().start_media_controls();
    if launch.fullscreen {
        app.borrow_mut().enter_fullscreen();
    }
    if launch.settings {
        app.borrow_mut().open_settings();
    }
    slint::run_event_loop_until_quit()?;

    let app = APP.with(|slot| slot.borrow_mut().take());
    if let Some(app) = app {
        app.borrow_mut().save_session();
        // Hiding the window tears down the renderer, which must happen
        // before the engine (and with it libmpv) shuts down.
        let _ = window.hide();
        drop(app);
    }
    Ok(())
}

/// Options for libmpv: the user's settings plus paths and remembered state.
fn mpv_options(config: &Config, paths: Option<&Paths>, ui: &UiState) -> Vec<(String, String)> {
    let mut options = config.mpv_options();
    if config.audio.remember_volume
        && let Some(volume) = ui.volume
    {
        options.retain(|(name, _)| name != "volume");
        options.push(("volume".into(), format!("{:.0}", volume.clamp(0.0, 100.0))));
    }
    if ui.muted {
        options.push(("mute".into(), "yes".into()));
    }
    if let Some(paths) = paths {
        options.push(("screenshot-directory".into(), paths.screenshot_dir.to_string_lossy().into_owned()));
    }
    options.push(("screenshot-template".into(), "Irys %F %wH-%wM-%wS".into()));
    options.push(("screenshot-format".into(), "png".into()));
    options
}

pub(super) fn open_history(config: &Config, paths: Option<&Paths>) -> Option<History> {
    if !config.privacy.history {
        return None;
    }
    let path = &paths?.history_file;
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(%error, "could not create the data folder; history is off");
        return None;
    }
    match History::open(path) {
        Ok(history) => Some(history),
        Err(error) => {
            tracing::warn!(%error, "could not open the history; it is off for this session");
            None
        }
    }
}

impl App {
    fn on_player_events(&mut self, events: Vec<PlayerEvent>) {
        let mut changes = Changes::default();
        for event in &events {
            let was_paused = self.state.paused;
            let was_ended = self.state.ended;
            changes.merge(self.state.apply(event));
            match event {
                PlayerEvent::FileStarted => self.on_file_started(),
                PlayerEvent::FileLoaded => self.on_file_loaded(),
                PlayerEvent::FileEnded { reason, error } => self.on_file_ended(*reason, error.as_deref()),
                PlayerEvent::Restarted => self.on_seek_finished(),
                PlayerEvent::CommandReply { request, error } => self.on_reply(*request, error.as_deref()),
                PlayerEvent::Property(Observed::EofReached, _) if self.state.ended && !was_ended => {
                    self.on_end_reached();
                }
                PlayerEvent::Property(Observed::Pause, _) if self.state.paused && !was_paused => {
                    self.save_progress();
                }
                _ => {}
            }
        }
        self.push_state(&changes);
        if !self.state.paused && self.last_progress_save.elapsed() >= PROGRESS_SAVE_INTERVAL {
            self.save_progress();
        }
    }

    /// Save everything that should survive a restart.
    fn save_session(&mut self) {
        self.save_config();
        self.save_progress();
        self.ui.show_remaining = self.window.global::<crate::Playback>().get_show_remaining();
        self.ui.volume = Some(self.state.volume);
        self.ui.muted = self.state.muted;
        if !self.window.window().is_fullscreen() && self.compact_restore.is_none() {
            self.capture_geometry();
        }
        let Some(paths) = &self.paths else { return };
        if let Err(error) = self.ui.save(&paths.state_file) {
            tracing::warn!(%error, "could not save the window state");
        }
    }
}
