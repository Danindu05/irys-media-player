# Changelog

Notable changes to Irys Player. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.1] - 2026-12-17

### Fixed

- The pointer hides again during playback. It stayed in view when the
  controls hid while the mouse was still.

## [0.1.0] - 2026-12-15

The first release.

### Added

- Playback of nearly every format libmpv supports, including 10-bit HEVC,
  H.264, AV1 and VP9 video, and network streams over HTTP(S), RTSP, RTMP,
  SRT, UDP and other protocols. libmpv is loaded at startup (0.34 or newer).
- Video drawn inside the window through the libmpv render API, with the
  controls drawn over it.
- A welcome screen with open actions and recently played media.
- Auto-hiding playback controls: seek bar with chapters, buffered ranges and
  a time preview, volume, speed, audio and subtitle tracks, aspect ratio,
  zoom, rotation, screenshots and frame stepping. Jumps made in quick
  succession add up, even while the video is still seeking.
- Subtitles: embedded and external tracks, automatic loading of matching
  files, delay, size, font, colours, outline, background, position and
  character encoding.
- Resume from the last position, with the audio and subtitle tracks chosen
  per file, and the speed if that is turned on, kept in a local SQLite
  history.
- Playlists: several files or whole folders in natural order, shuffle,
  repeat one or all, automatic next file, and M3U and M3U8 files.
- Full screen, where the window buttons show when the pointer nears the top
  of the screen; a compact always-on-top view; a custom or native title bar;
  dark, light or system theme; and accent colours.
- A settings window with general, playback, video, audio, subtitle,
  interface, keyboard shortcut, privacy and about sections.
- Keyboard shortcuts that can be changed in the settings, mouse gestures and
  a context menu.
- Keyboard access to the whole interface: Tab reaches the controls, the seek
  bar and the recent list, with a focus ring; the flyouts, the playlist, the
  media information and every setting work from the keyboard; the URL and
  media information dialogs keep Tab inside them.
- A media information dialog.
- A command line: `--open-folder`, `--fullscreen`, `--no-resume`,
  `--new-window` and `--settings`.
- Single instance: opening media while Irys runs hands it to the open window.
- System media controls: MPRIS on Linux and the System Media Transport
  Controls on Windows.
- The screen stays on while a video plays: the screensaver, screen locking
  and automatic suspend wait until it pauses or stops.
- Linux desktop entry and AppStream metadata; the window's application ID
  matches them.
- Windows executable with an icon, version information and a manifest for
  high-DPI screens and long paths, without a console window.
- Portable use with the `IRYS_HOME` environment variable.
- A settings file that cannot be read is kept as `config.toml.invalid`
  instead of being overwritten when a setting changes.
- Continuous integration on Linux and Windows.
- A release workflow that builds a Debian package, an AppImage and a Flatpak
  bundle for Linux and a portable ZIP and an installer for Windows, with
  SHA-256 checksums. The AppImage, the Flatpak and the Windows packages
  include libmpv; the Flatpak's and the Windows one are built from pinned
  sources. Each package carries the license texts of what it holds, and
  each release the source code of everything its packages hold. The
  installer can add Irys to *Open with* for media files, without making it
  the default player.
- Documentation: README, architecture, building, troubleshooting, roadmap,
  contributing guide and third-party notices.

### Security

- libmpv never reads user configuration, runs scripts or calls youtube-dl.
- Media sources are validated: only files and known network protocols reach
  libmpv.
- Stream addresses are redacted (no credentials, query strings or fragments)
  in logs, the history and the media controls.
- The single-instance socket is private to the user, and the Windows named
  pipe refuses remote clients.

[Unreleased]: https://github.com/Danindu05/irys-media-player/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Danindu05/irys-media-player/releases/tag/v0.1.1
[0.1.0]: https://github.com/Danindu05/irys-media-player/releases/tag/v0.1.0
