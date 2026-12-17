# Irys Player

**Cinema. Simplified.**

![Irys Player paused on a scene from the Sintel trailer, with the controls showing](docs/screenshots/player.png)

Irys Player is a native, minimal, open-source media player for Linux and
Windows, written in Rust with [Slint](https://slint.dev/) and
[libmpv](https://mpv.io/). The video fills the window, the controls stay out of
the way until you need them, and it plays nearly anything libmpv can, including
10-bit HEVC (x265) and H.264 (x264) in MKV and MP4.

## Features

- **Plays almost anything** through libmpv and FFmpeg: MKV, MP4, WebM, AVI,
  MOV, TS, FLAC, Opus and more, plus network streams (HTTP(S), RTSP, RTMP, SRT,
  UDP and others) and M3U playlists.
- **Picks up where you left off**: the position and the audio and subtitle
  tracks are remembered for each file, and the speed too if you turn that on.
- **Subtitles**: embedded and external tracks, automatic loading of matching
  files, delay, size, font, colours, outline, background and position.
- **Audio**: track selection, output device, delay, volume up to 100 % and
  mute.
- **Video**: hardware decoding, quality presets, aspect ratio and scaling,
  zoom, rotation, brightness, contrast and saturation, debanding, frame
  stepping and screenshots.
- **Chapters**: marks on the timeline; *previous* and *next* step through
  chapters before moving between files.
- **Playlists**: open several files or a whole folder, shuffle, repeat one or
  all, and play the next file automatically.
- **A window that gets out of the way**: auto-hiding controls, full screen, a
  compact always-on-top view, a custom or native title bar, light, dark or
  system theme, and accent colours.
- **Fits the desktop**: one window for all the files you open (optional),
  drag and drop, media keys and the system's media controls (MPRIS on Linux,
  System Media Transport Controls on Windows), and a desktop entry on Linux.
  The screen stays on while a video plays.
- **Private**: no telemetry, no network access except the streams you open.
  libmpv runs without scripts, configuration files or youtube-dl.

## Screenshots

| The *More* menu | Settings |
| --- | --- |
| ![The More menu open over a paused video of desert dunes, with aspect ratio, rotation, zoom, repeat and shuffle](docs/screenshots/menu.png) | ![The Video page of Settings, with hardware decoding, scaling quality, picture size and colour controls](docs/screenshots/settings.png) |

The video in these screenshots is the trailer for
[Sintel](https://durian.blender.org/), © copyright Blender Foundation |
durian.blender.org, licensed under
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). More screenshots
and their details are in [docs/screenshots](docs/screenshots/README.md).

## Supported platforms

- Linux x86_64 (X11 and Wayland)
- Windows 10 and 11, x86_64

## Installing

Download Irys from the
[releases page](https://github.com/Danindu05/irys-media-player/releases).

- **Windows:** run the `-setup.exe` installer, or unpack the
  `-windows-x86_64.zip` anywhere and start `Irys.exe`. The builds are not
  code-signed, so Windows may show *Windows protected your PC* the first
  time; see
  [docs/troubleshooting.md](docs/troubleshooting.md#windows-says-windows-protected-your-pc).
- **Debian and Ubuntu:** `sudo apt install ./irys-player_*_amd64.deb`. It
  uses the system's libmpv.
- **Other Linux distributions:** the AppImage carries its own libmpv. Make it
  executable with `chmod +x Irys-Player-*-x86_64.AppImage`, then run it.
- **Flatpak:** `flatpak install --user Irys-Player-*-x86_64.flatpak`, then
  `flatpak run io.github.danindu05.IrysPlayer`. It takes the freedesktop
  runtime from Flathub.

The `.deb` and the AppImage need glibc 2.35 or newer: Ubuntu 22.04, Debian 12
or newer. `SHA256SUMS`, next to the downloads, holds the checksum of every file;
check a download with `sha256sum -c --ignore-missing SHA256SUMS`.

## Building from source

Irys needs Rust 1.95 or newer (install it with [rustup](https://rustup.rs/)).
libmpv is loaded when Irys starts rather than linked, so building needs no mpv
headers.

### Linux

Install a C compiler, `pkg-config` and the fontconfig headers, plus libmpv to
run it. On Debian and Ubuntu:

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libmpv2
```

On Fedora: `sudo dnf install gcc pkgconf-pkg-config fontconfig-devel mpv-libs`.
On Arch: `sudo pacman -S base-devel fontconfig mpv`.

Then build and run:

```sh
git clone https://github.com/Danindu05/irys-media-player.git
cd irys-media-player
cargo build --release
./target/release/irys
```

libmpv 0.34 or newer works (`libmpv.so.2`, or `libmpv.so.1` on older systems).

### Windows

1. Install Rust with the MSVC toolchain and the *Desktop development with
   C++* workload of Visual Studio or its Build Tools.
2. Build with `cargo build --release`.
3. Put `libmpv-2.dll` next to `target\release\irys.exe`, or set the
   `IRYS_LIBMPV` environment variable to its full path. Irys does not look
   for it on `PATH` or in the current folder. The Windows ZIP of Irys holds
   the one its packages ship, and
   [docs/building.md](docs/building.md#libmpv-for-windows) shows how to build
   it. Other builds work too, such as the `mpv-dev-x86_64` archives of
   [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases).

See [docs/building.md](docs/building.md) for details, tests and packaging.

## Usage

```text
Usage: irys [OPTIONS] [MEDIA]...

Arguments:
  [MEDIA]...  Files, folders, playlists or network addresses to play

Options:
      --open-folder <FOLDER>  Play every video and song in a folder
      --fullscreen            Start in full screen
      --no-resume             Play from the beginning instead of where the media was left
      --new-window            Open a new window even if Irys is already running
      --settings              Open the settings window as well
  -h, --help                  Print help
  -V, --version               Print version
```

When Irys is already running, opening another file hands it to the open
window (turn this off under *Settings → General*).

Settings live in `~/.config/irys/config.toml` on Linux and
`%APPDATA%\Irys\config\config.toml` on Windows. Set `IRYS_HOME` to a folder
to keep settings, history and everything else there instead.

## Keyboard shortcuts

Every shortcut can be changed under *Settings → Keyboard shortcuts*: click
one and press the new keys.

| Action | Keys |
| --- | --- |
| Play or pause | Space, K |
| Back / forward a few seconds | Left / Right |
| Back / forward 10 seconds | J / L |
| Go to the beginning / near the end | Home / End |
| Previous / next frame | Comma / Period |
| Previous / next file or chapter | P / N |
| Volume up / down | Up / Down |
| Mute | M |
| Slower / faster / normal speed | [ / ] / Backspace |
| Next subtitle / audio track | C / A |
| Subtitles earlier / later | Z / X |
| Screenshot | S |
| Full screen | F, F11 |
| Compact view | Ctrl+Shift+M |
| Leave full screen or close a panel | Escape |
| Open files / a folder / a URL | Ctrl+O / Ctrl+Shift+O / Ctrl+L |
| Playlist | Ctrl+P |
| Media information | I |
| Settings | Ctrl+, |
| Quit | Ctrl+Q |

## Architecture

The interface is written in Slint and drawn with OpenGL; libmpv renders the
video into a texture inside the same window through its render API. A thread
owns the libmpv core and turns its events into one playback state that the
interface reflects. Settings, history (SQLite), playlists, single-instance
messaging and the system media controls each have their own module.

See [docs/architecture.md](docs/architecture.md).

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

Irys Player is free software, licensed under the GNU General Public License,
version 3 or later; see [LICENSE](LICENSE). It is built on libmpv, FFmpeg,
Slint and other projects under their own licenses, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The screenshots show frames
from the Sintel trailer, © copyright Blender Foundation | durian.blender.org,
under CC BY 3.0.
