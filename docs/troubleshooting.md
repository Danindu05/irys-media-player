# Troubleshooting

Common problems and what to do about them. If none of this helps, open an
issue with the log described in [Collecting a log](#collecting-a-log).

## Irys does not start

### "libmpv could not be found"

```text
Irys Player could not start: libmpv could not be found (tried: …)
```

Irys plays media through libmpv, which it loads when it starts.

- **Linux:** install your distribution's libmpv package: `libmpv2` on Debian
  12 and Ubuntu 24.04, `libmpv1` on Ubuntu 22.04, `mpv-libs` on Fedora, `mpv`
  on Arch.
- **Windows:** put `libmpv-2.dll` in the same folder as `Irys.exe`
  (`irys.exe` when built from source), or set `IRYS_LIBMPV` to the DLL's full
  path. Irys does not search `PATH` or the current folder. See
  [building.md](building.md#windows).

The AppImage and the Windows ZIP and installer include libmpv. If one of them
shows this message, download it again.

On Windows, when Irys was not started from a terminal, the same message
appears in a dialog.

### Windows says "Windows protected your PC"

The Windows builds are not code-signed: signing needs a paid certificate.
Microsoft Defender SmartScreen therefore does not know the publisher, and may
stop the installer or `Irys.exe` the first time with *Windows protected your
PC*. Being unsigned does not mean that Microsoft has checked the file.

1. Check that the download is intact: compare its SHA-256 checksum with the
   line for it in `SHA256SUMS`, from the same release. In PowerShell:

   ```powershell
   Get-FileHash .\Irys-Player-<version>-windows-x86_64-setup.exe
   ```

   The two checksums must match; letter case does not matter.
2. Choose *More info*, then *Run anyway*.

### "Irys needs 1.109 or newer" or "is missing the … function"

The libmpv that was found is older than mpv 0.34. Install a newer one, or
point `IRYS_LIBMPV` at a newer copy.

### No window appears, or an error mentions OpenGL

Irys draws its window with OpenGL 3.2 or newer.

- Update the graphics driver.
- In a virtual machine or a remote session without 3D acceleration on Linux,
  Mesa's software renderer can stand in: `LIBGL_ALWAYS_SOFTWARE=1 irys`. It is
  slow, but it shows whether the graphics stack is the problem.

### The AppImage does not start

- Make it executable first: `chmod +x Irys-Player-*.AppImage`.
- An AppImage mounts itself with FUSE. Where FUSE is not available, as in
  some containers, start it with `--appimage-extract-and-run`, or unpack it
  once with `--appimage-extract` and start `squashfs-root/AppRun`.

## Playback

### Video stutters, the picture is corrupted, or the CPU is busy

Hardware decoding is set under *Settings → Video → Hardware decoding*:

- **Automatic** (the default) uses the graphics card for formats that libmpv
  knows to decode correctly there, and the processor for the rest.
- **Automatic, copy frames back** also decodes on the graphics card but copies
  every frame back to memory. Try it when the picture shows green blocks,
  flickers or stays black.
- **Off** decodes everything on the processor.

The media information dialog (`I`) shows how the file is decoded in the
*Decoding* row under *Video*: *Hardware (…)* or *Software*. 10-bit HEVC needs a graphics card that decodes it;
older cards fall back to the processor, which can be too slow for 4K.

*Scaling quality* (*Settings → Video*) set to *High* also needs a faster
graphics card.

### Only sound plays, no picture

The log contains `video output is unavailable; only audio will play` when
libmpv could not draw into Irys's OpenGL context. Collect a log with
`IRYS_MPV_LOG=v` and open an issue.

### No sound

- Check that Irys is not muted (`M`) and that the volume is up.
- Pick the output under *Settings → Audio → Output device*.
- The file may have no audio track, or audio may be turned off in the
  *Audio* menu of the controls. `A` switches to the next audio track.

### A network stream does not open

Irys opens `http`, `https`, `rtsp`, `rtsps`, `rtmp`, `rtmps`, `rtp`, `srt`,
`udp`, `mms`, `mmsh` and `ftp` addresses. Web pages that embed a video (such as
YouTube links) are not supported: Irys does not run youtube-dl or yt-dlp.

### The screen turns off or locks during a video

While a video plays, Irys asks the desktop to keep the screen on, and lets go
when it pauses or stops; it does not ask for music. On Linux it asks the
`org.freedesktop.ScreenSaver` D-Bus service that most desktops provide, or
else the XDG desktop portal. When neither answers, the log (see
[Collecting a log](#collecting-a-log)) says
`the desktop cannot keep the screen on during videos`: check that
`xdg-desktop-portal` and the portal backend for your desktop are installed.

## Subtitles

### Letters show as boxes or are missing

Subtitles are drawn with the fonts installed on the system. Scripts such as
Sinhala or Tamil need a font that covers them, for example the Noto fonts:

```sh
sudo apt install fonts-noto-core     # Debian and Ubuntu
```

You can also choose a font under *Settings → Subtitles → Font*.

### Accented or non-Latin letters look wrong

The subtitle file is probably not Unicode. Choose its encoding under
*Settings → Subtitles → Character encoding*.

### A subtitle file next to the video is not loaded

*Settings → Subtitles → Load matching subtitle files* loads files next to the
video whose names are similar to it. For other files, use
*Add subtitle file…* in the *Subtitles* menu of the controls, or drop the file
onto the window.

## The window

### Dropping files onto the window does nothing

In a native Wayland window, file drops do not reach Irys yet: winit, the
windowing library Irys uses, does not support them on Wayland. They work on
X11 and on Windows. Until that changes, open files with `Ctrl+O`, or start
Irys under XWayland:

```sh
WAYLAND_DISPLAY= irys
```

### Opening a file does not bring Irys to the front

When Irys is already running, opening another file hands it to the open
window. Desktops may refuse to raise that window (focus stealing
prevention), especially on Wayland; the file still plays. Use `--new-window`
for a separate window, or turn off
*Settings → General → Open files in the running window*.

### Media keys or the panel's media controls do nothing

- **Linux:** Irys publishes MPRIS on the session D-Bus as
  `org.mpris.MediaPlayer2.irys`. Check that it shows up with
  `playerctl -l` (from the `playerctl` package) while Irys is open. Without a
  session bus, media controls are not available.
- **Windows:** Irys registers with the System Media Transport Controls,
  which media keys and the media controls in the Windows volume flyout use.

## Settings and history

| What | Linux | Windows |
| --- | --- | --- |
| Settings | `~/.config/irys/config.toml` | `%APPDATA%\Irys\config\config.toml` |
| Window state | `~/.local/state/irys/state.toml` | `%LOCALAPPDATA%\Irys\data\state.toml` |
| History | `~/.local/share/irys/history.sqlite3` | `%APPDATA%\Irys\data\history.sqlite3` |

*Settings → About* shows the settings file in use. With `IRYS_HOME` set, all
of them live in that folder instead.

- **Reset everything:** *Settings → General → Reset all settings*, or quit
  Irys and delete `config.toml`. Shortcuts alone can be reset under
  *Settings → Keyboard shortcuts*.
- **A settings file that is not valid TOML** is ignored: Irys starts with
  the default settings and logs a warning. A section with a value of the
  wrong type falls back to that section's defaults. The file itself is left
  alone until you change a setting in the settings window; then Irys keeps it
  as `config.toml.invalid` next to the new `config.toml`, so you can copy your
  changes back.
- **History:** turn it off, or clear it or just the resume positions, under
  *Settings → Privacy*. Deleting `history.sqlite3` while Irys is closed has
  the same effect.

## Collecting a log

Irys logs to standard error. To capture a detailed log:

```sh
IRYS_LOG=debug IRYS_MPV_LOG=v irys --new-window video.mkv 2> irys.log
```

On Windows, in PowerShell:

```powershell
$env:IRYS_LOG = "debug"; $env:IRYS_MPV_LOG = "v"
.\irys.exe --new-window video.mkv 2> irys.log
```

Addresses of network streams are shortened to the scheme, host and path in
everything Irys logs, libmpv's messages included: user names, passwords,
query strings and fragments are left out. File paths are logged as they are,
so look through the log before you attach it to an issue.
