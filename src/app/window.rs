//! The main window: remembered size and position, full screen, the mini
//! view, pointer tracking for the auto-hiding controls, file drops, the
//! system theme and the video renderer.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slint::winit_030::winit::dpi::{LogicalSize, PhysicalPosition};
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::window::{Theme as WinitTheme, WindowAttributes};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, TimerMode};

use super::{App, with_app};
use crate::config::{ThemeMode, atomic};
use crate::player::media::{MediaKind, kind_of};
use crate::player::mpv::Mpv;
use crate::player::render::{NativeDisplay, VideoRenderer, native_display};
use crate::player::tracks::TrackKind;
use crate::{AppWindow, Shell, Theme};

/// Size of the mini view's longer side, in logical pixels.
const COMPACT_WIDTH: f32 = 480.0;
/// The smallest part of a remembered window that must be on a screen for
/// the position to be reused.
const MIN_VISIBLE: i32 = 64;

/// What the application remembers between runs, apart from the settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct UiState {
    pub window: Option<Geometry>,
    pub volume: Option<f64>,
    pub muted: bool,
    pub show_remaining: bool,
    pub last_folder: Option<PathBuf>,
}

impl UiState {
    pub fn load(path: &Path) -> UiState {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|error| {
                tracing::warn!(%error, "ignoring an unreadable window state file");
                UiState::default()
            }),
            Err(_) => UiState::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        atomic::write(path, text.as_bytes())
    }
}

/// A normal (not maximized) window's size in logical pixels and position in
/// physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Geometry {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

impl Geometry {
    /// The remembered size, kept within limits a window can use.
    pub fn size(&self) -> slint::LogicalSize {
        // A hand-edited state file may say `nan`, which `clamp` would keep.
        let limit = |value: f32, min: f32, max: f32| if value.is_nan() { min } else { value.clamp(min, max) };
        slint::LogicalSize::new(limit(self.width, 480.0, 7680.0), limit(self.height, 300.0, 4320.0))
    }

    /// Apply to the attributes of the window about to be created.
    pub fn apply(&self, attributes: WindowAttributes) -> WindowAttributes {
        let size = self.size();
        let mut attributes =
            attributes.with_inner_size(LogicalSize::new(size.width, size.height)).with_maximized(self.maximized);
        if let (Some(x), Some(y)) = (self.x, self.y) {
            attributes = attributes.with_position(PhysicalPosition::new(x, y));
        }
        attributes
    }
}

/// Name the window after the application, so desktops match it with its
/// desktop entry and icon: the Wayland app ID and the X11 window class.
pub fn identify(attributes: WindowAttributes) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    {
        // X11 and Wayland share this setting.
        use slint::winit_030::winit::platform::wayland::WindowAttributesExtWayland;
        attributes.with_name(crate::APP_ID, "irys")
    }
    #[cfg(not(target_os = "linux"))]
    {
        attributes
    }
}

/// Connect window events and the video renderer. `maximize` asks for the
/// window to be maximized once it is on screen.
pub(super) fn install(
    window: &AppWindow,
    mpv: Arc<Mpv>,
    mut maximize: bool,
) -> Result<(), slint::SetRenderingNotifierError> {
    let mut checked_position = false;
    window.window().on_winit_window_event(move |slint_window, event| {
        match event {
            // Slint creates the window hidden, and X11 window managers ignore
            // a request to maximize a window that is not on screen yet, so ask
            // again once it is. Other systems maximize it when it is created.
            WindowEvent::Occluded(false) if std::mem::take(&mut maximize) => {
                if !slint_window.is_maximized() {
                    slint_window.set_maximized(true);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = f64::from(slint_window.scale_factor());
                let (x, y) = ((position.x / scale) as f32, (position.y / scale) as f32);
                with_app(move |app| app.pointer_moved(x, y));
            }
            WindowEvent::CursorLeft { .. } => with_app(App::pointer_left),
            WindowEvent::HoveredFile(_) => with_app(|app| app.set_drop_hover(true)),
            WindowEvent::HoveredFileCancelled => with_app(|app| app.set_drop_hover(false)),
            WindowEvent::DroppedFile(path) => {
                let path = path.clone();
                with_app(move |app| app.file_dropped(path));
            }
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                if !checked_position {
                    checked_position = true;
                    keep_on_screen(slint_window);
                    let dark = slint_window.with_winit_window(|window| window.theme() != Some(WinitTheme::Light));
                    with_app(move |app| app.system_theme_changed(dark.unwrap_or(true)));
                }
                // Slint takes in the new size and state after this handler,
                // so look at the window once it has.
                slint::Timer::single_shot(Duration::ZERO, || with_app(App::window_changed));
            }
            WindowEvent::ThemeChanged(theme) => {
                let dark = *theme == WinitTheme::Dark;
                with_app(move |app| app.system_theme_changed(dark));
            }
            _ => {}
        }
        EventResult::Propagate
    });

    window.window().on_close_requested(|| {
        with_app(|app| app.quitting = true);
        slint::quit_event_loop().ok();
        slint::CloseRequestResponse::HideWindow
    });

    install_renderer(window, mpv)
}

/// Move the window back onto a screen if its remembered position is on a
/// monitor that is no longer connected.
fn keep_on_screen(window: &slint::Window) {
    window.with_winit_window(|winit_window| {
        let Ok(position) = winit_window.outer_position() else { return };
        let size = winit_window.outer_size();
        let visible = winit_window.available_monitors().any(|monitor| {
            let origin = monitor.position();
            let extent = monitor.size();
            let left = position.x.max(origin.x);
            let top = position.y.max(origin.y);
            let right = (position.x + size.width as i32).min(origin.x + extent.width as i32);
            let bottom = (position.y + size.height as i32).min(origin.y + extent.height as i32);
            right - left >= MIN_VISIBLE && bottom - top >= MIN_VISIBLE
        });
        if visible {
            return;
        }
        if let Some(monitor) = winit_window.primary_monitor().or_else(|| winit_window.available_monitors().next()) {
            let origin = monitor.position();
            let extent = monitor.size();
            let x = origin.x + (extent.width as i32 - size.width as i32).max(0) / 2;
            let y = origin.y + (extent.height as i32 - size.height as i32).max(0) / 2;
            tracing::info!("the remembered window position is off screen; centering");
            winit_window.set_outer_position(PhysicalPosition::new(x, y));
        }
    });
}

fn install_renderer(window: &AppWindow, mpv: Arc<Mpv>) -> Result<(), slint::SetRenderingNotifierError> {
    let weak = window.as_weak();
    let mut renderer: Option<VideoRenderer> = None;
    let mut started = false;
    window.window().set_rendering_notifier(move |state, api| {
        let Some(window) = weak.upgrade() else { return };
        match state {
            slint::RenderingState::BeforeRendering => {
                let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = api else { return };
                if !started {
                    started = true;
                    let redraw = window.as_weak();
                    let notify = move || {
                        let redraw = redraw.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(window) = redraw.upgrade() {
                                window.window().request_redraw();
                            }
                        });
                    };
                    let native = native_display(window.window());
                    // winit does not deliver file drops to Wayland windows yet.
                    let drops = !matches!(native, Some(NativeDisplay::Wayland(_)));
                    tracing::debug!(?native, drops, "starting video output");
                    window.global::<Shell>().set_drops_supported(drops);
                    // SAFETY: called inside the rendering notifier, with the
                    // window's OpenGL context current.
                    match unsafe { VideoRenderer::new(mpv.clone(), get_proc_address, native, notify) } {
                        Ok(created) => renderer = Some(created),
                        Err(error) => tracing::error!(%error, "video output is unavailable; only audio will play"),
                    }
                    with_app(App::video_output_ready);
                }
                if let Some(renderer) = renderer.as_mut() {
                    let size = window.window().size();
                    match renderer.render(size.width, size.height, false) {
                        Ok(Some(image)) => window.set_video_frame(image),
                        Ok(None) => {}
                        Err(error) => tracing::warn!(%error, "could not draw the video"),
                    }
                }
            }
            slint::RenderingState::RenderingTeardown => {
                // libmpv requires the render context to be freed while the
                // OpenGL context is current, which it is here.
                renderer = None;
            }
            _ => {}
        }
    })
}

impl App {
    pub(super) fn pointer_moved(&mut self, x: f32, y: f32) {
        let moved = self.pointer.is_none_or(|(old_x, old_y)| (old_x - x).abs() >= 2.0 || (old_y - y).abs() >= 2.0);
        self.pointer = Some((x, y));
        let shell = self.window.global::<Shell>();
        shell.set_pointer_x(x);
        shell.set_pointer_y(y);
        shell.set_pointer_inside(true);
        if moved {
            self.show_controls();
        }
    }

    pub(super) fn pointer_left(&mut self) {
        self.pointer = None;
        self.window.global::<Shell>().set_pointer_inside(false);
    }

    /// Show the controls and start the countdown to hide them again.
    pub(super) fn show_controls(&mut self) {
        self.window.global::<Shell>().set_controls_active(true);
        let delay = Duration::from_millis(self.config.interface.hide_delay_ms);
        self.hide_timer.start(TimerMode::SingleShot, delay, || {
            with_app(|app| app.window.global::<Shell>().set_controls_active(false));
        });
    }

    pub(super) fn set_drop_hover(&mut self, hovering: bool) {
        self.window.global::<Shell>().set_drop_hover(hovering);
    }

    /// Files arrive one event at a time; collect them, then open together.
    pub(super) fn file_dropped(&mut self, path: PathBuf) {
        self.window.global::<Shell>().set_drop_hover(false);
        self.dropped.push(path);
        self.drop_timer.start(TimerMode::SingleShot, Duration::from_millis(60), || with_app(App::open_dropped));
    }

    fn open_dropped(&mut self) {
        let paths = std::mem::take(&mut self.dropped);
        if paths.is_empty() {
            return;
        }
        let only_subtitles = paths.iter().all(|path| kind_of(path) == Some(MediaKind::Subtitle));
        if only_subtitles && self.state.has_media() {
            self.add_subtitles(paths.iter().map(|path| path.to_string_lossy().into_owned()).collect());
        } else {
            self.open_paths(paths, false);
        }
    }

    pub(super) fn system_theme_changed(&mut self, dark: bool) {
        self.system_dark = Some(dark);
        if self.config.general.theme == ThemeMode::System {
            self.window.global::<Theme>().set_dark(dark);
            self.apply_settings_theme();
        }
    }

    /// The window was moved or resized: track its state and remember the
    /// normal geometry.
    pub(super) fn window_changed(&mut self) {
        let window = self.window.window();
        let shell = self.window.global::<Shell>();
        shell.set_maximized(window.is_maximized());
        shell.set_fullscreen(window.is_fullscreen());
        if !window.is_maximized() && !window.is_fullscreen() && !shell.get_compact() && !window.is_minimized() {
            self.capture_geometry();
        }
        self.update_sub_margin();
    }

    pub(super) fn set_controls_cover(&mut self, height: f32) {
        self.controls_cover = height.max(0.0);
        self.update_sub_margin();
    }

    /// Lift subtitles above the control bar while it is visible.
    ///
    /// libmpv measures `sub-margin-y` in pixels of a 720-line window, so the
    /// bar height is scaled by the window height.
    fn update_sub_margin(&mut self) {
        let window = self.window.window();
        let height = window.size().to_logical(window.scale_factor()).height;
        if height < 1.0 {
            return;
        }
        let margin = sub_margin(self.controls_cover, height);
        if self.sub_margin != Some(margin) {
            self.sub_margin = Some(margin);
            self.engine.set_property("sub-margin-y", margin);
        }
    }

    pub(super) fn capture_geometry(&mut self) {
        let window = self.window.window();
        let scale = window.scale_factor();
        let size = window.size().to_logical(scale);
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        let maximized = window.is_maximized();
        // Keep the last normal size while maximized, so restoring works.
        let mut geometry = match (maximized, self.ui.window) {
            (true, Some(previous)) => previous,
            _ => {
                let position = window.position();
                Geometry { x: Some(position.x), y: Some(position.y), width: size.width, height: size.height, maximized }
            }
        };
        geometry.maximized = maximized;
        self.ui.window = Some(geometry);
    }

    pub(super) fn toggle_fullscreen(&mut self) {
        if self.window.global::<Shell>().get_compact() && !self.window.window().is_fullscreen() {
            self.toggle_compact();
        }
        let window = self.window.window();
        let shell = self.window.global::<Shell>();
        let fullscreen = !window.is_fullscreen();
        window.set_fullscreen(fullscreen);
        shell.set_fullscreen(fullscreen);
        self.show_controls();
    }

    pub(super) fn toggle_maximize(&mut self) {
        let window = self.window.window();
        let maximized = !window.is_maximized();
        window.set_maximized(maximized);
        self.window.global::<Shell>().set_maximized(maximized);
    }

    pub(super) fn minimize(&mut self) {
        self.window.window().set_minimized(true);
    }

    /// Switch between the normal window and the small always-on-top view.
    pub(super) fn toggle_compact(&mut self) {
        let window = self.window.window();
        let shell = self.window.global::<Shell>();
        if shell.get_compact() {
            shell.set_compact(false);
            shell.set_on_top(false);
            if let Some(geometry) = self.compact_restore.take() {
                window.set_size(slint::LogicalSize::new(geometry.width, geometry.height));
                if let (Some(x), Some(y)) = (geometry.x, geometry.y) {
                    window.set_position(slint::PhysicalPosition::new(x, y));
                }
                if geometry.maximized {
                    window.set_maximized(true);
                }
            }
            self.show_controls();
            return;
        }
        if !self.state.has_media() {
            return;
        }
        if window.is_fullscreen() {
            window.set_fullscreen(false);
            shell.set_fullscreen(false);
        }
        let scale = window.scale_factor();
        let size = window.size().to_logical(scale);
        let position = window.position();
        self.compact_restore = Some(Geometry {
            x: Some(position.x),
            y: Some(position.y),
            width: size.width,
            height: size.height,
            maximized: window.is_maximized(),
        });
        if window.is_maximized() {
            window.set_maximized(false);
        }
        let aspect = self
            .state
            .video_size()
            .filter(|_| self.state.selected(TrackKind::Video).is_some())
            .map_or(16.0 / 9.0, |(width, height)| width as f32 / height as f32)
            .clamp(0.5, 3.0);
        let (width, height) = if aspect >= 1.0 {
            (COMPACT_WIDTH, (COMPACT_WIDTH / aspect).max(160.0))
        } else {
            ((COMPACT_WIDTH * aspect).max(200.0), COMPACT_WIDTH)
        };
        shell.set_playlist_open(false);
        shell.set_compact(true);
        shell.set_on_top(self.config.interface.compact_on_top);
        // The normal view's minimum size is still in force, and Slint lowers
        // it only after this returns. Lift it first, or the window manager
        // keeps the window at least that big.
        window.with_winit_window(|winit_window| winit_window.set_min_inner_size(None::<LogicalSize<f32>>));
        window.set_size(slint::LogicalSize::new(width, height));
        self.show_controls();
    }

    /// Bring the window to the front, restoring it if minimized. Desktops
    /// that guard against focus stealing may only highlight it instead.
    pub(super) fn raise_window(&self) {
        self.window.window().with_winit_window(|window| {
            window.set_minimized(false);
            window.focus_window();
        });
    }

    pub(super) fn enter_fullscreen(&mut self) {
        if !self.window.window().is_fullscreen() {
            self.toggle_fullscreen();
        }
    }

    /// Close the window and quit.
    pub(super) fn close_window(&mut self) {
        self.quitting = true;
        let _ = self.window.hide();
        let _ = slint::quit_event_loop();
    }
}

/// libmpv's default subtitle margin, in pixels of a 720-line window.
const BASE_SUB_MARGIN: f32 = 22.0;

/// The `sub-margin-y` that keeps subtitles clear of `covered` logical pixels
/// at the bottom of a window `height` logical pixels tall.
fn sub_margin(covered: f32, height: f32) -> i64 {
    let extra = if height >= 1.0 { covered * 720.0 / height } else { 0.0 };
    // libmpv accepts 0..=300.
    (BASE_SUB_MARGIN + extra).round().clamp(0.0, 300.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitles_clear_the_control_bar() {
        assert_eq!(sub_margin(0.0, 720.0), 22);
        assert_eq!(sub_margin(110.0, 720.0), 132);
        // A taller window needs fewer 720-line pixels for the same bar.
        assert_eq!(sub_margin(110.0, 1440.0), 77);
        // Tiny windows are capped at what libmpv accepts.
        assert_eq!(sub_margin(110.0, 200.0), 300);
    }

    #[test]
    fn window_state_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state.toml");
        let state = UiState {
            window: Some(Geometry { x: Some(-1200), y: Some(80), width: 1280.0, height: 720.0, maximized: true }),
            volume: Some(65.0),
            muted: true,
            show_remaining: true,
            last_folder: Some(PathBuf::from("/media/videos")),
        };
        state.save(&path).unwrap();
        let loaded = UiState::load(&path);
        assert_eq!(loaded.window, state.window);
        assert_eq!(loaded.volume, Some(65.0));
        assert!(loaded.muted && loaded.show_remaining);
        assert_eq!(loaded.last_folder, state.last_folder);
    }

    #[test]
    fn remembered_sizes_stay_within_limits() {
        let geometry = |width, height| Geometry { x: None, y: None, width, height, maximized: false };
        assert_eq!(geometry(960.0, 540.0).size(), slint::LogicalSize::new(960.0, 540.0));
        assert_eq!(geometry(100.0, 50.0).size(), slint::LogicalSize::new(480.0, 300.0));
        assert_eq!(geometry(20_000.0, f32::INFINITY).size(), slint::LogicalSize::new(7680.0, 4320.0));
        assert_eq!(geometry(f32::NAN, f32::NAN).size(), slint::LogicalSize::new(480.0, 300.0));
    }

    #[test]
    fn unreadable_state_falls_back_to_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state.toml");
        std::fs::write(&path, "window = 12\n[[[").unwrap();
        let loaded = UiState::load(&path);
        assert!(loaded.window.is_none());
        assert!(!loaded.muted);
    }
}
