# Third-party notices

Irys Player's own code is licensed under the GNU General Public License,
version 3 or later (see [LICENSE](LICENSE)). It is built on the projects below,
each under its own license. This file summarises them; each package carries
the license texts of what it holds, in the places named below.

## Slint

The user interface toolkit. [Slint](https://slint.dev/) is offered under
`GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`;
Irys uses it under the **GNU GPL version 3**. Because that option is version 3
only, Irys binaries, which include Slint, are distributed under GPL version 3.

## libmpv and FFmpeg

Playback is done by [libmpv](https://mpv.io/) (mpv's library), which uses
[FFmpeg](https://ffmpeg.org/) to read and decode media.

- mpv is licensed under GPL-2.0-or-later, or LGPL-2.1-or-later when built
  without its GPL parts.
- FFmpeg is licensed under LGPL-2.1-or-later, or GPL-2.0-or-later when built
  with GPL components.

Both are compatible with Irys's license. Irys does not link libmpv at build
time; it loads the library when it starts.

- **From source, the Debian package and other distribution packages:** the
  system's libmpv is used and is not part of Irys.
- **The Windows ZIP and installer** include `libmpv-2.dll`, which the
  release workflow builds from pinned sources with
  [`packaging/windows/build-libmpv.sh`](packaging/windows/build-libmpv.sh).
  It holds mpv and FFmpeg, both built with their GPL parts, and libplacebo,
  libass, FreeType, HarfBuzz, FriBidi, dav1d, uchardet, libxml2, zlib-ng and
  GNU libiconv, and the runtime of the compiler that built it, GCC for
  MinGW-w64. `LIBMPV.txt` next to it lists them with their versions and
  licenses, and the `licenses` folder holds their license texts.
- **The Flatpak** includes libmpv (mpv 0.42.0), FFmpeg 9.1 (built with its
  GPL parts), libplacebo, libass, uchardet and libXpresent, built from
  pinned sources, and takes the other libraries from the freedesktop
  runtime. Their license texts are in
  `/app/share/licenses/io.github.danindu05.IrysPlayer`.
- **The AppImage** includes Ubuntu 22.04's libmpv (mpv 0.34.1), FFmpeg 4.4 and
  the libraries they need, with each package's Debian copyright file under
  `usr/share/doc`. That file says Ubuntu's libmpv binaries are under
  GPL-3.0-or-later, because they link libsmbclient.

As the GPL and LGPL require, each release has the complete source code of the
libraries its packages bundle attached next to them, as described in
[docs/building.md](docs/building.md#sources).

Some formats are covered by patents in some countries. Irys does not include
or enable any codec on its own; what plays depends on the libmpv and FFmpeg
build in use.

## Icons

The interface icons in `assets/icons` come from
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons),
Copyright (c) 2020 Microsoft Corporation, used under the MIT License (see
[assets/icons/LICENSE](assets/icons/LICENSE)).

The Irys logo in `assets/logo` is original work, part of Irys Player and
licensed with it.

## Fonts

Irys bundles no fonts; text is drawn with the fonts installed on the system.

## Rust crates

Irys is built with about 300 Rust crates on Linux and 230 on Windows,
Slint's included, counting the ones that end up in the program and not those
that only run while it builds. Apart from Slint, they are under permissive
licenses compatible with the GPL:

- MIT and Apache-2.0 (most of them, often as a choice of either)
- Unicode-3.0 (the ICU4X crates used for text handling)
- BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, Unlicense and CC0-1.0
- MPL-2.0 (`option-ext`, used to find the per-user folders)
- BSL-1.0 (`clipboard-win` and `error-code`, on Windows only)

Each package lists these crates with their license texts in
`rust-crates.txt`, which
[`packaging/crate-licenses.py`](packaging/crate-licenses.py) writes: in
`/usr/share/doc/irys-player` in the Debian package and the AppImage, in
`/app/share/licenses/io.github.danindu05.IrysPlayer/irys` in the Flatpak,
and in the `licenses` folder of the Windows packages.
