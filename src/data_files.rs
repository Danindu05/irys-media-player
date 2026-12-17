//! Checks that the files under `data/` and the Windows installer script agree
//! with the code: they list what Irys opens, and name the application alike.

use std::collections::HashMap;

use clap::Parser;

use crate::player::media::{AUDIO_EXTENSIONS, MIME_TYPES, PLAYLIST_EXTENSIONS, URL_SCHEMES, VIDEO_EXTENSIONS};
use crate::{APP_ID, APP_NAME};

const DESKTOP_ENTRY: &str = include_str!("../data/io.github.danindu05.IrysPlayer.desktop");
const METAINFO: &str = include_str!("../data/io.github.danindu05.IrysPlayer.metainfo.xml");
const INSTALLER: &str = include_str!("../packaging/windows/irys.iss");

/// The value of `key` in the desktop entry's main group.
fn entry(key: &str) -> &'static str {
    DESKTOP_ENTRY
        .lines()
        .take_while(|line| !line.starts_with("[Desktop Action"))
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_else(|| panic!("the desktop entry has no {key}"))
}

/// The installer's `[Registry]` entries, each as its parameters by name.
fn registry_entries() -> Vec<HashMap<&'static str, String>> {
    INSTALLER
        .lines()
        .skip_while(|line| *line != "[Registry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty() && !line.starts_with(';'))
        .map(|line| {
            line.split("; ")
                .map(|parameter| {
                    let (name, value) = parameter.split_once(": ").unwrap_or_else(|| panic!("cannot read {line}"));
                    (name, unquote(value))
                })
                .collect()
        })
        .collect()
}

/// An Inno Setup parameter value without its quotes.
fn unquote(value: &str) -> String {
    match value.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => value.to_owned(),
    }
}

#[test]
fn desktop_entry_lists_what_irys_opens() {
    let types: Vec<&str> = entry("MimeType").split_terminator(';').collect();
    assert_eq!(types, MIME_TYPES);
    let protocols: Vec<&str> = entry("X-KDE-Protocols").split(',').collect();
    let expected: Vec<&str> = std::iter::once("file").chain(URL_SCHEMES.iter().copied()).collect();
    assert_eq!(protocols, expected);
}

#[test]
fn data_files_name_the_application_alike() {
    assert_eq!(entry("Name"), APP_NAME);
    assert_eq!(entry("Icon"), APP_ID);
    assert_eq!(entry("StartupWMClass"), APP_ID);
    assert!(METAINFO.contains(&format!("<id>{APP_ID}</id>")));
    assert!(METAINFO.contains(&format!("<name>{APP_NAME}</name>")));
    assert!(METAINFO.contains(&format!(r#"<launchable type="desktop-id">{APP_ID}.desktop</launchable>"#)));
    assert!(INSTALLER.lines().any(|line| line == format!("AppName={APP_NAME}")));
}

#[test]
fn installer_offers_what_irys_opens() {
    let expected: Vec<(String, &str)> = [
        ("IrysPlayer.Video", VIDEO_EXTENSIONS),
        ("IrysPlayer.Audio", AUDIO_EXTENSIONS),
        ("IrysPlayer.Playlist", PLAYLIST_EXTENSIONS),
    ]
    .into_iter()
    .flat_map(|(program, extensions)| extensions.iter().map(move |extension| (format!(".{extension}"), program)))
    .collect();
    let entries = registry_entries();
    let open_with: Vec<(String, &str)> = entries
        .iter()
        .filter_map(|entry| {
            let extension = entry["Subkey"].strip_prefix(r"Software\Classes\")?.strip_suffix(r"\OpenWithProgids")?;
            Some((extension.to_owned(), entry["ValueName"].as_str()))
        })
        .collect();
    let default_apps: Vec<(String, &str)> = entries
        .iter()
        .filter(|entry| entry["Subkey"] == r"Software\Irys Player\Capabilities\FileAssociations")
        .map(|entry| (entry["ValueName"].clone(), entry["ValueData"].as_str()))
        .collect();
    assert_eq!(open_with, expected);
    assert_eq!(default_apps, expected);
}

/// Setup only registers file types when the user ticks the task for it, and
/// never takes one over: the default program of every type stays as it was.
#[test]
fn installer_registers_file_types_only_when_asked() {
    for entry in registry_entries() {
        let subkey = entry["Subkey"].as_str();
        assert_eq!(entry["Root"], "HKA", "{subkey}");
        assert_eq!(entry.get("Tasks").map(String::as_str), Some("associate"), "{subkey}");
        let allowed = subkey.starts_with(r"Software\Classes\IrysPlayer.")
            || subkey.starts_with(r"Software\Irys Player")
            || subkey == r"Software\RegisteredApplications"
            || (subkey.starts_with(r"Software\Classes\.") && subkey.ends_with(r"\OpenWithProgids"));
        assert!(allowed, "Setup must not write {subkey}");
    }
}

/// Launchers pass files after `--`, so a name that starts with a dash is not
/// taken for an option.
#[test]
fn launchers_pass_files_after_a_double_dash() {
    assert_eq!(entry("Exec"), "irys -- %U");
    let commands: Vec<String> = registry_entries()
        .into_iter()
        .filter(|entry| entry["Subkey"].ends_with(r"\shell\open\command"))
        .map(|entry| entry["ValueData"].clone())
        .collect();
    assert_eq!(commands, [r#""{app}\Irys.exe" -- "%1""#; 3]);
    let cli = crate::Cli::try_parse_from(["irys", "--", "--fullscreen", r"C:\Films\a.mkv"]).unwrap();
    assert_eq!(cli.media, ["--fullscreen", r"C:\Films\a.mkv"]);
    assert!(!cli.fullscreen);
}
