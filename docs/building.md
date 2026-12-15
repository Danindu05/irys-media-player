# Building, testing and packaging

How to build Irys Player from source, run its checks, and what exists so far
for packaging. The [README](../README.md#building-from-source) has the short
version.

## Requirements

- **Rust 1.95 or newer**, from [rustup](https://rustup.rs/). The project uses
  the 2024 edition.
- **A C compiler**: the bundled SQLite is compiled from C.
- **libmpv 0.34 or newer at run time** (client API 1.109). Irys loads libmpv
  when it starts instead of linking it, so building needs no mpv headers or
  import library.
- **OpenGL 3.2 or newer** at run time: Slint's FemtoVG renderer draws the
  window with it, and libmpv renders video into the same context.

### Linux

You also need `pkg-config` and the fontconfig headers.

| Distribution | Command |
| --- | --- |
| Debian, Ubuntu | `sudo apt install build-essential pkg-config libfontconfig1-dev libmpv2` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config fontconfig-devel mpv-libs` |
| Arch | `sudo pacman -S base-devel fontconfig mpv` |

Ubuntu 22.04 ships libmpv as `libmpv1` (mpv 0.34), which works too. Debian 11
ships mpv 0.32, which is too old. The window works on X11 and Wayland.

### Windows

1. Install Rust with the default MSVC toolchain, and the *Desktop development
   with C++* workload of Visual Studio or of the Build Tools for Visual Studio.
2. Get `libmpv-2.dll`. The Windows ZIP of Irys holds the one its packages
   ship, which [`packaging/windows/build-libmpv.sh`](#libmpv-for-windows)
   builds on Linux. Other libmpv builds for 64-bit Windows work too, such as
   the `mpv-dev-x86_64` archives of
   [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases).

Irys looks for `libmpv-2.dll` (or `mpv-2.dll`, `mpv-1.dll`, `libmpv.dll`) in
this order:

1. the path in the `IRYS_LIBMPV` environment variable;
2. the folder that holds `irys.exe`;
3. the system folders Windows searches for DLLs that a program loads by
   name: the application folder, System32 and folders added for the process.

It never loads libmpv from the current folder or from `PATH`. For a debug
build, copy the DLL to `target\debug\`; for a release build, to
`target\release\`. The `vendor/` folder is ignored by git if you want to keep
the DLL in the checkout.

## Building and running

```sh
cargo build --release
./target/release/irys            # irys.exe on Windows
./target/release/irys --help
```

A debug build (`cargo build`, `cargo run -- <file>`) compiles faster and is
fine for most development. Add `--new-window` to test a change while another
Irys is open; otherwise the file is handed to the running window.

Use a separate settings folder for experiments so your own settings and
history stay untouched:

```sh
IRYS_HOME=/tmp/irys-test cargo run -- video.mkv
```

### Environment variables

| Variable | Effect |
| --- | --- |
| `IRYS_HOME` | Keep settings, window state, history and screenshots in this folder instead of the per-user locations |
| `IRYS_LIBMPV` | Full path of the libmpv library to load |
| `IRYS_LOG` | Log filter for Irys, in [`tracing` `EnvFilter`](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html) syntax, for example `debug` or `irys=trace`. The default is `warn,irys=info`. Logs go to standard error. |
| `IRYS_MPV_LOG` | The level of libmpv messages passed to the log: `fatal`, `error`, `warn` (the default), `info`, `v`, `debug` or `trace` |

## Tests

```sh
cargo test
```

Most modules have unit tests. The engine and libmpv tests write their own WAV
files and play them with a headless libmpv (no window, no audio output). On a
machine without libmpv they print `skipping: …` and pass without running. CI
runs them on Linux, where it installs libmpv, and on Windows, with a
`libmpv-2.dll` built as for the Windows packages.

### Before sending a change

Run the same checks as CI:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

On Linux, also validate the files in `data/` when you change them:

```sh
desktop-file-validate data/*.desktop
appstreamcli validate --no-net data/*.metainfo.xml
```

`src/data_files.rs` adds unit tests that keep the desktop entry's MIME types
and protocols in step with the code.

### Continuous integration

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on every push
to `main` and on pull requests:

- **Format and desktop files** (Ubuntu 24.04): `cargo fmt --check`,
  `desktop-file-validate` and `appstreamcli validate`, and
  `packaging/crate-licenses.py` for Linux and Windows, which fails when a
  crate has no license text (see [Packaging](#packaging)).
- **libmpv for Windows** (Ubuntu 24.04): builds `libmpv-2.dll` as the
  release workflow does (see [libmpv for Windows](#libmpv-for-windows)), or
  takes it from the cache when neither the script nor its workflow changed.
- **Linux** (Ubuntu 24.04, with libmpv) and **Windows** (latest Windows
  Server): `cargo clippy --all-targets --locked -- -D warnings` and
  `cargo test --locked`. On Windows the tests run against that
  `libmpv-2.dll`.

Changes that only touch Markdown, `docs/` or `LICENSE` do not start a run.
Packages come from a separate workflow; see [Packaging](#packaging).

## Icons

The logo's PNG sizes and the Windows `.ico` are generated from the SVGs in
`assets/logo` by a small tool in the workspace:

```sh
cargo run -p irys-icon-gen -- assets/logo/irys.svg assets/logo/irys-small.svg assets/logo
```

`build.rs` embeds `assets/logo/irys.ico` into the Windows executable together
with the version information and `data/windows/irys.manifest`.

## Installing for your user on Linux

Until packages exist, you can install a build for your own account. This puts
Irys in the application menu and lets file managers offer it for media files;
it does not change which application opens them by default.

```sh
cargo build --release
install -Dm755 target/release/irys ~/.local/bin/irys
install -Dm644 data/io.github.danindu05.IrysPlayer.desktop \
  ~/.local/share/applications/io.github.danindu05.IrysPlayer.desktop
install -Dm644 data/io.github.danindu05.IrysPlayer.metainfo.xml \
  ~/.local/share/metainfo/io.github.danindu05.IrysPlayer.metainfo.xml
install -Dm644 assets/logo/irys.svg \
  ~/.local/share/icons/hicolor/scalable/apps/io.github.danindu05.IrysPlayer.svg
for size in 16 24 32 48 64 128 256 512; do
  install -Dm644 assets/logo/png/irys-$size.png \
    ~/.local/share/icons/hicolor/${size}x${size}/apps/io.github.danindu05.IrysPlayer.png
done
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

`~/.local/bin` must be on your `PATH`; on many distributions it is once the
folder exists and you log in again. To remove Irys again, delete those files
and run `update-desktop-database ~/.local/share/applications` once more.

## Packaging

The [release workflow](../.github/workflows/release.yml) builds every package
on GitHub Actions. Run it by hand to get the packages as workflow artifacts,
or push a version tag such as `v0.1.0` to also get a draft GitHub release
with them, to review and publish by hand. A tag that does not match the
version in `Cargo.toml`, or the first release listed in
[the AppStream data](../data/io.github.danindu05.IrysPlayer.metainfo.xml),
stops the workflow. The packages and their
[sources](#sources) come with one `SHA256SUMS` file. The workflow keeps the
packages as the `packages` artifact for 90 days and the sources as `sources`
for 14; a tagged release keeps its own copies.

| Package | Built on | Contents |
| --- | --- | --- |
| `irys-player_<version>-1_amd64.deb` | Ubuntu 22.04 | Irys, the desktop entry, AppStream data and icons. libmpv comes from the system (`libmpv2` or `libmpv1`). |
| `Irys-Player-<version>-x86_64.AppImage` | Ubuntu 22.04 | Irys with Ubuntu 22.04's libmpv (mpv 0.34) and the libraries it needs. |
| `Irys-Player-<version>-x86_64.flatpak` | The freedesktop runtime 26.08 | Irys with libmpv and the libraries it needs that the runtime lacks, built from pinned sources; see [Flatpak](#flatpak). |
| `Irys-Player-<version>-windows-x86_64.zip` | Windows (`windows-latest`); libmpv on Ubuntu 24.04 | `Irys.exe` and `libmpv-2.dll`, with the license texts of the libraries in it, ready to run from any folder. |
| `Irys-Player-<version>-windows-x86_64-setup.exe` | Windows (`windows-latest`); libmpv on Ubuntu 24.04 | The same files in an installer. |

Each package ships the license texts of what it holds, as
[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) describes, and each
release carries the sources of what its packages hold. For the Rust crates,
[`packaging/crate-licenses.py`](../packaging/crate-licenses.py) writes
`rust-crates.txt`: the crates built into Irys for one target, each with its
license and the license texts it publishes. It runs once cargo has the
crates, for example after a build, and needs Python 3. The Windows builds
are not code-signed, so Windows may warn before running them; release notes
say so.

### Sources

The GPL and LGPL ask for the source code of everything a package holds to
be offered with it, so the release workflow writes these archives and
attaches them to each release:

| Archive | Holds |
| --- | --- |
| `Irys-Player-<version>-source.tar.xz` | Irys at the release's commit and every Rust crate it builds with, in `vendor/`, set up so that `cargo build --release --locked --offline` needs no network connection. It covers Irys in every package, and the Debian package holds nothing else. |
| `Irys-Player-<version>-appimage-sources.tar` | Ubuntu's source packages of the libraries in the AppImage, at the versions it holds, with a list of which library came from which package, and the source of the AppImage runtime and of the libfuse it links in. |
| `Irys-Player-<version>-flatpak-sources.tar` | The sources of the libraries the Flatpak manifest builds, as flatpak-builder downloaded them. |
| `Irys-Player-<version>-windows-sources.tar` | The sources of the Windows packages' `libmpv-2.dll`: the source archives it was built from, as their projects publish them, libplacebo packed from Git with its submodules, and the script that built it, with the versions of the tools it used. |

To write them by hand:

```sh
packaging/source-archive.sh            # from a checkout without changes
packaging/linux/appimage-sources.sh    # after build-appimage.sh, on the same system
packaging/flatpak/collect-sources.sh   # after building the Flatpak with flatpak-builder
packaging/windows/build-libmpv.sh out  # writes out/libmpv-sources.tar with the library
```

`appimage-sources.sh` takes each source package from the system's `deb-src`
entries when they have that version, and from Launchpad, which keeps every
version Ubuntu published, otherwise, checking each file against the SHA-256
its `.dsc` gives.

### Debian package

[cargo-deb](https://github.com/kornelski/cargo-deb) builds it from
`[package.metadata.deb]` in `Cargo.toml`:

```sh
cargo install cargo-deb --version 3.8.0 --locked
cargo build --release --locked
packaging/crate-licenses.py target/rust-crates.txt
cargo deb --no-build
```

The package lands in `target/debian/`. Build it on the oldest distribution
it should install on; the release workflow uses Ubuntu 22.04.

### AppImage

```sh
cargo build --release --locked
packaging/linux/build-appimage.sh
```

The script bundles the system's libmpv and the libraries it needs using
[linuxdeploy](https://github.com/linuxdeploy/linuxdeploy), which it downloads
with the AppImage runtime at pinned versions checked against their SHA-256
digests. The AppImage lands in `dist/`. It runs where glibc is at least as
new as on the build system, so build it on the oldest distribution it should
run on. linuxdeploy copies the Debian copyright file of every library it
bundles into the AppImage, under `usr/share/doc`, and the script writes
`rust-crates.txt` next to Irys's own license there.

### libmpv for Windows

The Windows packages ship `libmpv-2.dll`, which
[`packaging/windows/build-libmpv.sh`](../packaging/windows/build-libmpv.sh)
builds on Ubuntu 24.04 with the MinGW-w64 cross compiler. It downloads the
sources of mpv, FFmpeg, libplacebo, libass and the libraries they use, each
pinned by version and SHA-256 or, for libplacebo, by commit, and links them
all into the one DLL, which needs only DLLs that come with Windows. FFmpeg
has every decoder, demuxer and protocol, as in the Flatpak, with D3D11 and
DXVA2 hardware decoding and Schannel for HTTPS.

```sh
sudo apt install gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix \
  binutils-mingw-w64-x86-64 meson ninja-build cmake nasm pkgconf python3 \
  curl git xz-utils
packaging/windows/build-libmpv.sh out
```

In `out/libmpv/` it writes `libmpv-2.dll`; `LIBMPV.txt`, which lists the
libraries in it with their versions and licenses; and a `licenses` folder
with their license texts. The Windows packages hold all three. It also
writes `out/libmpv-sources.tar`, the archive of its sources that releases
attach. Before that, it checks that the DLL exports the render API Irys
uses, imports only DLLs that come with Windows, and is marked for ASLR and
DEP.

Set `IRYS_LIBMPV_WORK` to a folder to build there, so that a rerun skips
the libraries it built before. To move a library to a new version, change
its line in the list of archives, SHA-256 included, and its version wherever
else the script names it. The [libmpv workflow](../.github/workflows/libmpv.yml)
runs the script for the release workflow and for CI; run it by hand to try
a change.

### Windows ZIP and installer

Build Irys on Windows with `cargo build --release --locked`, and libmpv as
[above](#libmpv-for-windows). The ZIP holds one folder with `Irys.exe`
(renamed from `irys.exe`), what `build-libmpv.sh` writes in `libmpv/`,
`LICENSE` as `LICENSE.txt`, `README.md`, `THIRD_PARTY_NOTICES.md` and
`licenses/rust-crates.txt`; the release workflow shows the exact steps. The
installer is made from that folder with Inno Setup 6.3 or newer:

```powershell
ISCC.exe /DAppVersion=0.1.0 /DPortableDir=<that folder> packaging\windows\irys.iss
```

Setup installs for the current user, or for all users when the user chooses
so (`/CURRENTUSER` and `/ALLUSERS` choose for silent installs). It registers
file types only when the user ticks the task for it, and then Irys only joins
*Open with* and *Default apps*: Setup never makes it the default player. A
unit test in `src/data_files.rs` keeps the installer's file types in step with
the player's, and the release workflow installs, checks and uninstalls each
installer it builds.

### Code signing (optional)

Signing is an optional release step, and nothing in Irys or its workflows
depends on it. The Windows builds are not signed now, and the release notes
say so. To sign them, use a code signing certificate and a timestamp server,
for example with `signtool sign /fd SHA256 /tr <timestamp server URL> /td
SHA256` from the Windows SDK, plus the options that pick the certificate.
Sign `Irys.exe` and `libmpv-2.dll` in the folder before the ZIP and the
installer are made from it, and the installer through Inno Setup's
`SignTool` directive, which signs the uninstaller inside it too. Sign before
`SHA256SUMS` is written, then update the release notes and
[troubleshooting](troubleshooting.md#windows-says-windows-protected-your-pc).

### Flatpak

[The manifest](../packaging/flatpak/io.github.danindu05.IrysPlayer.yml)
builds Irys on the freedesktop runtime 26.08, with libmpv and the libraries
it needs that the runtime lacks: FFmpeg, libplacebo, libass, uchardet and
libXpresent, each pinned by version and SHA-256 or by commit. The crates
come from `cargo-sources.json`, which
[flatpak-cargo-generator](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo)
writes from `Cargo.lock`, so that the build runs offline:

```sh
python3 flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
flatpak-builder --user --install-deps-from=flathub --force-clean --repo=repo \
  flatpak_app packaging/flatpak/io.github.danindu05.IrysPlayer.yml
flatpak build-bundle repo Irys-Player.flatpak io.github.danindu05.IrysPlayer \
  --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo
```

The generator needs the Python packages `aiohttp` and `tomlkit`; the
release workflow pins it to a commit, checks its SHA-256 and shows the exact
steps. The bundle installs with `flatpak install --user`, which takes the
runtime from Flathub. The license texts of Irys, its crates and the
libraries built for it are in
`/app/share/licenses/io.github.danindu05.IrysPlayer`.
