# Architecture

How Irys Player is put together: the threads, how playback state moves
between libmpv and the interface, and what each module does. It is written for
people changing the code; the [README](../README.md) covers using and building
Irys.

## Overview

Irys is a single Rust program built on three libraries:

- **libmpv** reads, decodes and plays media. Irys loads it at startup
  (`src/player/ffi.rs`) instead of linking it, so building needs no mpv
  headers and one binary works with any libmpv from 0.34 (client API 1.109)
  on.
- **Slint** draws the interface. The `.slint` files under `ui/` are compiled
  into Rust by `build.rs`.
- **winit** and **OpenGL** (through Slint's FemtoVG renderer) provide the
  window. libmpv renders video into a texture of the window's own OpenGL
  context, so there is one native window with the controls drawn over the
  video.

The interface holds no playback logic. Rust owns all state and pushes it into
Slint globals; the interface only reports what the user asked for, through
callbacks.

```text
            user input                       libmpv events
                │                                  │
     ┌──────────▼──────────┐            ┌──────────┴──────────┐
     │ Slint UI (ui/*.slint)│            │ mpv-events thread   │
     │ callbacks            │            │ (player/engine.rs)  │
     └──────────┬──────────┘            └──────────┬──────────┘
                │ with_app                         │ invoke_from_event_loop
                ▼                                  ▼
     ┌──────────────────────────────────────────────────────────┐
     │ App (src/app), on the UI thread                          │
     │  PlaybackState · Playlist · Config · History · Keymap     │
     └──────┬───────────────────┬───────────────────┬───────────┘
            │ commands          │ globals           │ snapshots
            ▼                   ▼                   ▼
       Engine (libmpv)     Slint UI          media controls
                                             (MPRIS / SMTC)
```

## Threads

Everything that changes application state runs on the UI thread (Slint's
event loop), inside `with_app` (`src/app/mod.rs`). Other threads never touch
`App`; they post closures to the UI thread with
`slint::invoke_from_event_loop`. `App` therefore needs no locks.

| Thread | What it does |
| --- | --- |
| UI thread | Owns `App`: the engine handle, the playback state, the playlist, the settings and the history. Makes every OpenGL and `mpv_render_*` call. |
| `mpv-events` | Waits for libmpv events and sends them to the UI thread in batches of `PlayerEvent`. |
| libmpv's own threads | Demuxing, decoding and audio output. The render update callback only asks the UI thread for a redraw. |
| `file-dialog` | Shows one native file dialog, so the video keeps playing while it is open. |
| `media-info`, `versions` | Make blocking libmpv queries for the media information dialog and the *About* page. |
| `instance` and `instance-request` | Accept command lines sent by later launches (see [Single instance](#single-instance)). |
| `mpris` (Linux) | Owns the D-Bus connection for MPRIS. zbus answers calls on its own executor thread. |
| `keep-awake` | Asks the desktop to keep the screen on while a video plays, and lets it go again (see [System integration](#system-integration)). |

## Playback

### Opening media

Everything that names media (the command line, file dialogs, drag and drop,
the playlist, other instances, MPRIS's `OpenUri`) goes through
`player::media::Source`. A source is either a local file or a URL with one of
the schemes in `URL_SCHEMES` (HTTP(S), RTSP(S), RTMP(S), RTP, SRT, UDP, MMS,
MMSH and FTP). Anything else, such as mpv's own protocols (`av://`,
`lavfi://`, `memory://`) or option strings, is rejected before it reaches
libmpv.

`app/library.rs` builds the playlist from sources, applies the resume point
and remembered tracks from the history, and asks the engine to load the file.

### The engine

`player/engine.rs` owns one libmpv core (`player/mpv.rs`, a safe wrapper
around the raw bindings in `player/ffi.rs`). The core is configured for
embedding and locked down before it starts:

- `vo=libmpv`: video goes through the render API.
- `config=no`, `load-scripts=no`, `ytdl=no` and the built-in scripts turned
  off: no user mpv configuration, scripts (Lua, JavaScript or C plugins) or
  youtube-dl. libmpv has each of these options only when it is built with
  what the option turns off. The libmpv in the Windows packages and the one
  in the Flatpak have no Lua, so they lack `ytdl` and the built-in script
  options, and the Windows one lacks `load-scripts` too. The engine accepts
  that: a missing option has nothing to turn off.
- No on-screen controller, OSD, terminal output or default key bindings: Irys
  draws its own interface and handles input itself.
- `reset-on-next-file` for zoom, pan, rotation, aspect, audio delay and
  subtitle delay, so adjustments to one file do not leak into the next.

The engine observes a fixed set of properties (`player/events.rs`). The
`mpv-events` thread waits for changes, coalesces high-frequency ones such as
the playback position (at most one every 100 ms) and posts the batch to the UI
thread. Commands from the UI thread are sent asynchronously, so a slow command
never blocks drawing.

### Playback state

`player/state.rs` holds `PlaybackState`, the one authoritative description of
what is playing: position, duration, pause, volume, tracks, chapters, speed,
errors and so on. Only engine events change it. `app/view.rs` copies it into
the Slint globals after each batch, and `app/controls.rs` turns it into a
snapshot for the system media controls.

Tracks and chapters are parsed from libmpv's `track-list` and `chapter-list`
(`player/tracks.rs`, using the owned `mpv_node` values in `player/node.rs`).

### Video output

`player/render.rs` draws video with the libmpv render API, inside Slint's
rendering notifier:

1. In the `BeforeRendering` phase the window's OpenGL context is current.
   libmpv draws the current frame into a framebuffer-backed texture owned by
   `VideoRenderer`.
2. The texture is handed to Slint as a borrowed OpenGL image and composited
   like any other element, under the controls, panels and dialogs.
3. The image only changes when the window size does, so each new frame costs
   exactly one repaint. libmpv asks for it through its update callback.

The renderer needs OpenGL 3.2 or newer; `app/mod.rs` asks Slint's backend
selector for it. On Linux the X11 or Wayland display is passed to libmpv so
hardware decoding can hand frames to OpenGL directly.

## The application layer

`src/app` is the controller. `App` lives on the UI thread and is reached
through `with_app`. Its methods are grouped by topic:

| File | Responsibility |
| --- | --- |
| `mod.rs` | Startup, the `App` struct, engine options and engine events |
| `actions.rs` | Playback commands, keyboard shortcuts, mouse gestures and on-screen messages |
| `library.rs` | Opening media, the playlist, resume points and the recent list |
| `view.rs` | Slint callbacks, and copying state into the globals |
| `window.rs` | Window geometry, full screen, the mini view, the auto-hiding controls, file drops, the system theme and the video renderer |
| `controls.rs` | What the system media controls show and the commands they send |
| `dialogs.rs` | Native file dialogs on their own threads |
| `info.rs` | The media information dialog |
| `settings/` | The settings window (`mod.rs`) and its rows: what each shows and how a change updates the configuration (`catalog.rs`) |

## The interface

The Slint files describe the look; Rust decides what is shown.

| File | Contents |
| --- | --- |
| `ui/main.slint` | The main window. Layers from bottom to top: video, welcome view, player overlay, title bar, playlist, dialogs, drop target and tooltips. |
| `ui/globals.slint` | The interface between Rust and Slint: globals that Rust fills and callbacks that report intent. |
| `ui/theme.slint` | Design tokens: colours, spacing, type, radii, icon sizes and motion. No component hard-codes a colour. |
| `ui/icons.slint` | The icon registry ([Fluent UI System Icons](../assets/icons/README.md), MIT) |
| `ui/settings.slint` | The settings window |
| `ui/views/` | The welcome screen, the player overlay with its control bar and flyouts, the playlist panel and the dialogs |
| `ui/components/` | Shared building blocks, the flyout pieces, the seek bar and the custom title bar |

The seek bar reports seeks with `final: false` while the user drags and once
more with `final: true` on release; Rust throttles them.

## Other modules

| Module | Responsibility |
| --- | --- |
| `config/` | Settings in TOML with per-section defaults and validation. Files are replaced atomically (`atomic.rs`): written next to the target, flushed and renamed, so a crash never leaves a partial file. |
| `history/` | Resume positions, recent files and the tracks chosen per file, in SQLite. URLs are stored without credentials, query strings or fragments. |
| `playlist/` | The play queue: ordering, shuffle and repeat, as pure logic (`mod.rs`), plus M3U and M3U8 reading and writing (`m3u.rs`). |
| `instance.rs` | Single instance (below). |
| `media_controls/` | MPRIS on Linux (`mpris.rs`) and the Windows System Media Transport Controls (`smtc.rs`, through souvlaki). |
| `keep_awake.rs` | Keeps the screen on while a video plays. |
| `ui/shortcuts.rs` | Actions, key combinations, the default bindings and user overrides. |
| `utils/` | Natural file name ordering (`Episode 2` before `Episode 10`) and time formatting. |

## Files on disk

| What | Linux | Windows |
| --- | --- | --- |
| Settings (`config.toml`) | `~/.config/irys/` | `%APPDATA%\Irys\config\` |
| Window state (`state.toml`): size, position, volume, last folder | `~/.local/state/irys/` | `%LOCALAPPDATA%\Irys\data\` |
| History (`history.sqlite3`) | `~/.local/share/irys/` | `%APPDATA%\Irys\data\` |
| Screenshots | `~/Pictures/Irys/` | `Pictures\Irys\` |
| Instance lock and socket | `$XDG_RUNTIME_DIR/irys/` (`$XDG_RUNTIME_DIR/app/<app ID>/` in Flatpak) | `%LOCALAPPDATA%\Irys\data\` (lock file) |

With `IRYS_HOME` set, all of them live in that one folder instead
(`screenshots/` for the pictures). Without `XDG_RUNTIME_DIR` on Linux, every
launch opens its own window. The settings file is only written when a
setting is changed in the settings window, shortly after the last change.

## Single instance

The first Irys to start takes a lock file (`irys.lock`) and listens on a
local socket: a Unix socket (`irys.sock`) in a folder only the user can
enter, or a named pipe that refuses remote clients on Windows. A later launch
sends its command line there and exits, and the running window opens the
media.

- Only the lock decides which process serves. The system releases it when
  that process exits, even after a crash, so a stale socket never blocks a
  new instance.
- Requests start with a magic value and a version, and their size is capped.
- If the running instance does not answer in time, the new launch opens its
  own window.

`--new-window` and the *Single instance* setting skip all of this.

## System integration

- **Linux:** the window's application ID and `WM_CLASS` are
  `io.github.danindu05.IrysPlayer`, matching the desktop entry and AppStream
  metadata in `data/`. Unit tests in `src/data_files.rs` check that the
  desktop entry's MIME types and protocols, and the file types the Windows
  installer offers, match what the code accepts.
- **MPRIS** (`media_controls/mpris.rs`) publishes `org.mpris.MediaPlayer2.irys`
  on the session bus, or `.instance<pid>` when that name is taken. The UI
  thread sends snapshots to the `mpris` thread, which emits the change signals,
  so the UI never waits on D-Bus.
- **Windows:** `build.rs` embeds the icon, version information and an
  application manifest (`data/windows/irys.manifest`: per-monitor DPI
  awareness, long paths, UTF-8 code page and common controls v6). The
  executable uses the Windows subsystem and attaches to the parent console,
  if there is one, so `irys --help` still prints. Startup errors are shown in
  a message box when there is no console.
- **SMTC** (`media_controls/smtc.rs`) connects media keys and the volume
  flyout to the window's controls.
- **Keeping the screen on** (`keep_awake.rs`): libmpv cannot stop the
  screensaver for a window that is not its own, so Irys asks for it while a
  video plays (not while paused, at the end, or for a song's cover). On Linux
  it calls `Inhibit` on `org.freedesktop.ScreenSaver`, or on the XDG desktop
  portal's `org.freedesktop.portal.Inhibit` (idle flag) where that service is
  missing; a Flatpak can reach the portal without extra permissions. On
  Windows it sets the execution state of the `keep-awake` thread with
  `ES_DISPLAY_REQUIRED` and `ES_SYSTEM_REQUIRED`. The UI thread sends only
  changes, and the thread acts on the latest one.

## Security and privacy

- No telemetry and no network access except the media the user opens.
- libmpv never reads user configuration, never runs scripts and never calls
  youtube-dl or yt-dlp.
- Media sources are validated before they reach libmpv (see
  [Opening media](#opening-media)).
- URLs are redacted (credentials, query strings and fragments removed) before
  they are logged, shown in media information or stored in the history.
- On Windows libmpv is loaded by full path or from the application folder,
  System32 and folders added explicitly, never from the current folder or
  `PATH`.
- The playback history stays on the machine and can be turned off or cleared
  under *Settings → Privacy*.

## Testing

`cargo test` runs the unit tests in each module. Pure logic such as the
playlist, shortcuts, settings, M3U files and time formatting is tested
directly. Engine and libmpv tests generate their own WAV files
(`src/test_support.rs`) and play them with a headless libmpv; on a machine
without libmpv they print `skipping: …` and pass without running. See
[building.md](building.md#tests) for the full list of checks.
