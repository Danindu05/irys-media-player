//! Irys Player — Cinema. Simplified.

// A window and no console on Windows; see `attach_console`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod config;
#[cfg(test)]
mod data_files;
mod history;
mod instance;
mod keep_awake;
mod media_controls;
mod player;
mod playlist;
#[cfg(test)]
mod test_support;
mod ui;
mod utils;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};

slint::include_modules!();

/// The name people see.
pub const APP_NAME: &str = "Irys Player";
/// The reverse-DNS application ID: the desktop entry, AppStream data, the
/// Flatpak and the window class all use it.
pub const APP_ID: &str = "io.github.danindu05.IrysPlayer";

/// A native, minimal media player.
#[derive(Debug, Parser)]
#[command(name = "irys", version, about = "Irys Player: Cinema. Simplified.")]
struct Cli {
    /// Files, folders, playlists or network addresses to play.
    #[arg(value_name = "MEDIA")]
    media: Vec<String>,
    /// Play every video and song in a folder.
    #[arg(long, value_name = "FOLDER")]
    open_folder: Option<PathBuf>,
    /// Start in full screen.
    #[arg(long)]
    fullscreen: bool,
    /// Play from the beginning instead of where the media was left.
    #[arg(long)]
    no_resume: bool,
    /// Open a new window even if Irys is already running.
    #[arg(long)]
    new_window: bool,
    /// Open the settings window as well.
    #[arg(long)]
    settings: bool,
}

fn main() -> ExitCode {
    #[cfg(windows)]
    attach_console();
    let cli = Cli::parse();
    let mut media = cli.media;
    if let Some(folder) = cli.open_folder {
        if !folder.is_dir() {
            Cli::command()
                .error(clap::error::ErrorKind::InvalidValue, format!("{} is not a folder", folder.display()))
                .exit();
        }
        media.insert(0, folder.to_string_lossy().into_owned());
    }
    init_logging();
    let launch = app::Launch {
        media,
        no_resume: cli.no_resume,
        fullscreen: cli.fullscreen,
        settings: cli.settings,
        new_window: cli.new_window,
    };
    match app::run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            eprintln!("Irys Player could not start: {error:#}");
            #[cfg(windows)]
            report_startup_failure(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

/// Print to the terminal Irys was started from, if any: Windows gives
/// programs without a console of their own no output otherwise.
#[cfg(windows)]
fn attach_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn AttachConsole(process_id: u32) -> i32;
    }
    // Fails harmlessly when started from Explorer or a shortcut.
    AttachConsole(ATTACH_PARENT_PROCESS);
}

/// Say why Irys could not start when no terminal shows it, as when it is
/// opened from Explorer or the Start menu.
#[cfg(windows)]
fn report_startup_failure(reason: &str) {
    use std::io::IsTerminal;
    if !std::io::stderr().is_terminal() {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(APP_NAME)
            .set_description(format!("Irys Player could not start.\n\n{reason}"))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
}

/// Log to standard error. `IRYS_LOG` takes a filter such as `debug` or
/// `irys=debug,mpv=info`. Colours only go to a terminal, so a log saved to a
/// file stays readable.
fn init_logging() {
    use std::io::IsTerminal;
    let filter = tracing_subscriber::EnvFilter::try_from_env("IRYS_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,irys=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(std::io::stderr().is_terminal())
        .with_writer(std::io::stderr)
        .init();
}
