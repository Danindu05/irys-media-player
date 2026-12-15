#!/usr/bin/env bash
# Builds libmpv-2.dll, the libmpv in the Windows packages of Irys Player:
# mpv's library, with FFmpeg and the other libraries it needs linked into
# the one file, so that it needs nothing that Windows does not have. Every
# source is pinned below by version and SHA-256, or by commit. It runs on
# Ubuntu 24.04, cross-compiling with MinGW-w64, with these packages:
#
#   gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix
#   binutils-mingw-w64-x86-64 meson ninja-build cmake nasm pkgconf
#   python3 curl git xz-utils
#
#   packaging/windows/build-libmpv.sh OUTPUT
#
# It writes to the OUTPUT folder:
#
#   libmpv/libmpv-2.dll   the library
#   libmpv/LIBMPV.txt     what it holds, and under which licenses
#   libmpv/licenses/      their license texts
#   libmpv-sources.tar    the sources it was built from, with this script
#
# It builds in a new temporary folder, or in IRYS_LIBMPV_WORK, where a
# rerun skips the steps that finished. The source archives are downloaded
# to that folder, or taken from IRYS_LIBMPV_DOWNLOADS: the downloads folder
# of a libmpv-sources.tar builds the same library without a network.
set -euo pipefail

# The source archives, where they come from and their SHA-256. The
# versions are the releases that were current when the list was made.
archives='
libiconv-1.19.tar.gz https://ftp.gnu.org/pub/gnu/libiconv/libiconv-1.19.tar.gz 88dd96a8c0464eca144fc791ae60cd31cd8ee78321e67397e25fc095c4a19aa6
zlib-ng-2.3.3.tar.gz https://github.com/zlib-ng/zlib-ng/archive/refs/tags/2.3.3.tar.gz f9c65aa9c852eb8255b636fd9f07ce1c406f061ec19a2e7d508b318ca0c907d1
dav1d-1.5.5.tar.xz https://downloads.videolan.org/pub/videolan/dav1d/1.5.5/dav1d-1.5.5.tar.xz ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e
freetype-2.14.3.tar.xz https://download.savannah.gnu.org/releases/freetype/freetype-2.14.3.tar.xz 36bc4f1cc413335368ee656c42afca65c5a3987e8768cc28cf11ba775e785a5f
fribidi-1.0.16.tar.xz https://github.com/fribidi/fribidi/releases/download/v1.0.16/fribidi-1.0.16.tar.xz 1b1cde5b235d40479e91be2f0e88a309e3214c8ab470ec8a2744d82a5a9ea05c
harfbuzz-14.2.0.tar.xz https://github.com/harfbuzz/harfbuzz/releases/download/14.2.0/harfbuzz-14.2.0.tar.xz 94017020f96d025bb66ae91574e4cf334bcad23e8175a8a40565b3721bc2eaff
libass-0.17.5.tar.xz https://github.com/libass/libass/releases/download/0.17.5/libass-0.17.5.tar.xz 2dca25c0e0c837ddf00b52011b3f82cac1e4ddd3ad018227806b0c2288864acc
uchardet-0.0.8.tar.xz https://www.freedesktop.org/software/uchardet/releases/uchardet-0.0.8.tar.xz e97a60cfc00a1c147a674b097bb1422abd9fa78a2d9ce3f3fdcc2e78a34ac5f0
libxml2-2.15.4.tar.xz https://download.gnome.org/sources/libxml2/2.15/libxml2-2.15.4.tar.xz 98087fd181d9070724f3fbc65c7377db03038eb92bd882374daff44940138821
ffmpeg-9.1.tar.xz https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
mpv-0.42.0.tar.gz https://github.com/mpv-player/mpv/archive/v0.42.0.tar.gz bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd
'
# libplacebo has no release archives with its submodules, so it comes from
# Git, at the commit of its tag, and is packed here with them.
placebo_repository=https://code.videolan.org/videolan/libplacebo.git
placebo_tag=v7.387.0
placebo_commit=275f7dea27924cdd34ab2e6c20e448b6bc4fab65

# The DLLs that libmpv-2.dll may import, all part of Windows: those mpv,
# FFmpeg and the other libraries link with there, and the API sets
# (api-ms-win-*) that some of the MinGW-w64 import libraries name.
allowed_imports='advapi32.dll avrt.dll bcrypt.dll crypt32.dll d3d11.dll d3d9.dll dbghelp.dll dwmapi.dll
dxgi.dll dxva2.dll gdi32.dll imm32.dll kernel32.dll msvcrt.dll ncrypt.dll ntdll.dll ole32.dll oleaut32.dll
opengl32.dll psapi.dll secur32.dll shcore.dll shell32.dll shlwapi.dll ucrtbase.dll user32.dll uxtheme.dll
version.dll winmm.dll ws2_32.dll'

host=x86_64-w64-mingw32

if [ $# -ne 1 ]; then
    echo "usage: $0 OUTPUT" >&2
    exit 2
fi
output=$(realpath -m -- "$1")
script=$(realpath -- "${BASH_SOURCE[0]}")
# windres preprocesses with $host-gcc, which the packages make the posix one.
for tool in "$host-gcc-posix" "$host-g++-posix" "$host-gcc" "$host-ar" "$host-windres" meson ninja cmake \
    nasm pkg-config python3 curl git xz; do
    if ! command -v "$tool" > /dev/null; then
        echo "error: $tool is missing: install the packages named at the top of $0" >&2
        exit 1
    fi
done

if [ -n "${IRYS_LIBMPV_WORK:-}" ]; then
    work=$(realpath -m -- "$IRYS_LIBMPV_WORK")
else
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
fi
downloads=$(realpath -m -- "${IRYS_LIBMPV_DOWNLOADS:-$work/downloads}")
src=$work/src
prefix=$work/prefix
mkdir -p "$downloads" "$src" "$prefix" "$work/done"

# Only the libraries built here: none of the build machine's.
export PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig
unset PKG_CONFIG_PATH PKG_CONFIG_SYSROOT_DIR

# Every library is static, linked into libmpv-2.dll at the end. Features
# that are not asked for are left out, and meson never downloads code.
cat > "$work/cross.ini" << EOF
[binaries]
c = '$host-gcc-posix'
cpp = '$host-g++-posix'
ar = '$host-ar'
nm = '$host-nm'
strip = '$host-strip'
windres = '$host-windres'
dlltool = '$host-dlltool'
pkg-config = 'pkg-config'
nasm = 'nasm'

[properties]
pkg_config_libdir = '$prefix/lib/pkgconfig'

[built-in options]
buildtype = 'release'
default_library = 'static'
auto_features = 'disabled'
wrap_mode = 'nofallback'

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF

# step NAME: runs build_NAME, unless an earlier run in the same work folder
# finished it.
step() {
    if [ -e "$work/done/$1" ]; then
        echo "$1: built before"
        return
    fi
    echo "::group::$1"
    "build_$1"
    echo "::endgroup::"
    touch "$work/done/$1"
}

# unpack ARCHIVE: unpacks a source archive into src, afresh.
unpack() {
    local folder=$src/${1%.tar.*}
    rm -rf -- "$folder" "$folder-build"
    tar -xf "$downloads/$1" -C "$src"
}

# meson_build FOLDER [OPTION...]: builds and installs a meson project in src.
meson_build() {
    local source=$src/$1 build=$src/$1-build
    shift
    meson setup "$build" "$source" --cross-file "$work/cross.ini" --prefix "$prefix" --libdir lib "$@" ||
        { tail -n 40 "$build/meson-logs/meson-log.txt" >&2; return 1; }
    meson compile -C "$build"
    meson install -C "$build" --quiet
}

# cmake_build FOLDER [OPTION...]: builds and installs a CMake project in src.
cmake_build() {
    local source=$src/$1 build=$src/$1-build
    shift
    cmake -S "$source" -B "$build" -G Ninja -Wno-dev \
        -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
        -DCMAKE_C_COMPILER="$host-gcc-posix" -DCMAKE_CXX_COMPILER="$host-g++-posix" \
        -DCMAKE_RC_COMPILER="$host-windres" -DCMAKE_AR="$(command -v "$host-ar")" \
        -DCMAKE_RANLIB="$(command -v "$host-ranlib")" -DCMAKE_FIND_ROOT_PATH="$prefix" \
        -DCMAKE_FIND_ROOT_PATH_MODE_PROGRAM=NEVER -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=ONLY \
        -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=ONLY -DCMAKE_FIND_ROOT_PATH_MODE_PACKAGE=ONLY \
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
        -DBUILD_SHARED_LIBS=OFF "$@"
    cmake --build "$build"
    cmake --install "$build"
}

build_downloads() {
    local file url sha256
    while read -r file url sha256; do
        [ -n "$file" ] || continue
        if [ ! -e "$downloads/$file" ]; then
            echo "Downloading $url"
            curl --fail --location --silent --show-error --retry 5 --retry-all-errors \
                --output "$downloads/$file.part" "$url" < /dev/null
            mv -- "$downloads/$file.part" "$downloads/$file"
        fi
        if ! echo "$sha256  $downloads/$file" | sha256sum --check --quiet --strict; then
            echo "error: $file does not have the SHA-256 this script expects" >&2
            exit 1
        fi
    done <<< "$archives"

    local archive=$downloads/libplacebo-$placebo_tag.tar.xz checkout=$work/git/libplacebo-$placebo_tag
    if [ ! -e "$archive" ]; then
        rm -rf -- "$checkout"
        git clone --quiet --depth 1 --branch "$placebo_tag" --recurse-submodules --shallow-submodules \
            "$placebo_repository" "$checkout"
        if [ "$(git -C "$checkout" rev-parse HEAD)" != "$placebo_commit" ]; then
            echo "error: libplacebo's tag $placebo_tag is not at commit $placebo_commit" >&2
            exit 1
        fi
        tar --exclude-vcs --sort=name --owner=0 --group=0 --numeric-owner \
            --mtime="@$(git -C "$checkout" log -1 --format=%ct)" -C "$work/git" -cf - "libplacebo-$placebo_tag" |
            xz -T0 > "$archive.part"
        mv -- "$archive.part" "$archive"
    fi
}

build_iconv() {
    unpack libiconv-1.19.tar.gz
    mkdir "$src/libiconv-1.19-build"
    (
        cd "$src/libiconv-1.19-build"
        # Subtitles come in many encodings: the extra ones include the DOS
        # code pages that uchardet can report.
        ../libiconv-1.19/configure --host="$host" --prefix="$prefix" --enable-static --disable-shared \
            --disable-nls --disable-rpath --enable-extra-encodings CC="$host-gcc-posix" CFLAGS=-O2
        make -j"$(nproc)"
        make install
    )
}

build_zlib() {
    unpack zlib-ng-2.3.3.tar.gz
    cmake_build zlib-ng-2.3.3 -DZLIB_COMPAT=ON -DBUILD_TESTING=OFF
}

build_dav1d() {
    unpack dav1d-1.5.5.tar.xz
    meson_build dav1d-1.5.5 -Denable_tools=false -Denable_tests=false
}

build_freetype() {
    unpack freetype-2.14.3.tar.xz
    meson_build freetype-2.14.3 -Dharfbuzz=disabled -Dzlib=disabled
}

build_fribidi() {
    unpack fribidi-1.0.16.tar.xz
    meson_build fribidi-1.0.16 -Ddocs=false -Dbin=false -Dtests=false
}

build_harfbuzz() {
    unpack harfbuzz-14.2.0.tar.xz
    meson_build harfbuzz-14.2.0 -Dfreetype=enabled -Draster=disabled -Dvector=disabled -Dgpu=disabled \
        -Dsubset=disabled -Dtests=disabled -Dutilities=disabled
}

build_libass() {
    unpack libass-0.17.5.tar.xz
    # Fonts come from DirectWrite.
    meson_build libass-0.17.5 -Ddirectwrite=enabled -Dasm=enabled
}

build_uchardet() {
    unpack uchardet-0.0.8.tar.xz
    # Its CMakeLists.txt predates CMake 4.
    cmake_build uchardet-0.0.8 -DBUILD_BINARY=OFF -DCMAKE_POLICY_VERSION_MINIMUM=3.5
}

build_libxml2() {
    unpack libxml2-2.15.4.tar.xz
    # Only the parser FFmpeg reads DASH and IMF manifests with: no network,
    # catalogs or modules.
    meson_build libxml2-2.15.4 -Dminimum=true -Dthreads=enabled
    # Built static on Windows, it compiles with LIBXML_STATIC, which its
    # headers need to link with it too, but its pkg-config file leaves that
    # out: put it there for FFmpeg.
    local pc=$prefix/lib/pkgconfig/libxml-2.0.pc
    sed -i 's/^Cflags:.*/& -DLIBXML_STATIC/' "$pc"
    if ! grep -q '^Cflags:.* -DLIBXML_STATIC$' "$pc"; then
        echo "error: could not add LIBXML_STATIC to $pc" >&2
        exit 1
    fi
}

build_libplacebo() {
    unpack "libplacebo-$placebo_tag.tar.xz"
    # OpenGL, which Irys renders with, and Dolby Vision metadata.
    meson_build "libplacebo-$placebo_tag" -Dopengl=enabled -Ddovi=enabled -Ddemos=false
}

build_ffmpeg() {
    unpack ffmpeg-9.1.tar.xz
    mkdir "$src/ffmpeg-9.1-build"
    (
        cd "$src/ffmpeg-9.1-build"
        # As for the Flatpak: every decoder, demuxer and protocol, and the
        # PNG encoder for screenshots. Windows adds hardware decoding and
        # TLS for HTTPS streams.
        ../ffmpeg-9.1/configure --prefix="$prefix" --target-os=mingw32 --arch=x86_64 \
            --enable-cross-compile --cross-prefix="$host-" --cc="$host-gcc-posix" --cxx="$host-g++-posix" \
            --pkg-config=pkg-config --pkg-config-flags=--static \
            --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib" \
            --enable-static --disable-shared --disable-debug --disable-doc --disable-programs \
            --disable-avdevice --disable-encoders --enable-encoder=png --disable-muxers \
            --enable-gpl --enable-libdav1d --enable-libxml2 --enable-iconv --enable-zlib \
            --enable-schannel --enable-d3d11va --enable-dxva2 \
            --disable-mediafoundation --disable-amf --disable-ffnvcodec --disable-vulkan ||
            { tail -n 40 ffbuild/config.log >&2; exit 1; }
        if ! grep -q '^#define HAVE_W32THREADS 1' config.h; then
            echo "error: FFmpeg would be built without Windows threads" >&2
            exit 1
        fi
        make -j"$(nproc)"
        make install
    )
}

build_mpv() {
    unpack mpv-0.42.0.tar.gz
    # Its D3D hardware decoding builds vf_d3d11vpp.c, which calls the D3D11
    # helpers, but meson.build only builds those with the D3D11 renderer,
    # ANGLE or Vulkan, none of which Irys uses: build them with the
    # hardware decoding too, by the test mpv makes for it further down.
    local meson=$src/mpv-0.42.0/meson.build
    sed -i "s/^if features\['d3d11'\] or features\['egl-angle-win32'\] or (features\['vulkan'\] and win32)$/& or get_option('d3d-hwaccel').require(win32).allowed()/" "$meson"
    if ! grep -q "or get_option('d3d-hwaccel').require(win32).allowed()$" "$meson"; then
        echo "error: could not make $meson build the D3D11 helpers" >&2
        exit 1
    fi
    # Only the library, with what Irys uses on Windows: OpenGL rendering,
    # hardware decoding with D3D11 and DXVA2, WASAPI audio, and subtitle
    # encodings found by uchardet and converted by iconv. Irys loads no
    # scripts or plugins, so Lua, JavaScript and C plugins stay out.
    # Linking it statically takes in the C and C++ runtime; libiconv and
    # libstdc++ are named here because meson does not find them itself.
    # mpv also builds C++, so meson checks for libiconv with the C++
    # compiler, which needs the include folder as much as the C one.
    local include="-I$prefix/include" link="-static -L$prefix/lib -liconv -lstdc++"
    meson_build mpv-0.42.0 --prefer-static --default-library=shared \
        -Dc_args="$include" -Dcpp_args="$include" -Dc_link_args="$link" -Dcpp_link_args="$link" \
        -Dlibmpv=true -Dcplayer=false -Dtests=false -Dbuild-date=false -Dgpl=true -Dlua=disabled \
        -Diconv=enabled -Duchardet=enabled -Dzlib=enabled -Dvector=enabled -Dwin32-threads=enabled \
        -Dwasapi=enabled -Dgl-win32=enabled -Dgl-dxinterop=enabled -Dplain-gl=enabled \
        -Dd3d-hwaccel=enabled -Dd3d9-hwaccel=enabled -Dgl-dxinterop-d3d9=enabled
}

for name in downloads iconv zlib dav1d freetype fribidi harfbuzz libass uchardet libxml2 libplacebo \
    ffmpeg mpv; do
    step "$name"
done

rm -rf -- "$output/libmpv"
mkdir -p "$output/libmpv"
dll=$output/libmpv/libmpv-2.dll
"$host-strip" --strip-unneeded -o "$dll" "$src/mpv-0.42.0-build/libmpv-2.dll"

# The DLL must load on a bare Windows: no MinGW runtime or other DLLs.
dump=$("$host-objdump" -p "$dll")
imports=$(sed -n 's/^\s*DLL Name: //p' <<< "$dump" | tr '[:upper:]' '[:lower:]' | sort -u)
echo "libmpv-2.dll imports:" $imports
for import in $imports; do
    if [[ $import != api-ms-win-*.dll ]] && ! grep -qwF -- "$import" <<< "$allowed_imports"; then
        echo "error: libmpv-2.dll needs $import, which is not part of Windows" >&2
        exit 1
    fi
done
if ! grep -qw mpv_render_context_create <<< "$dump"; then
    echo "error: libmpv-2.dll does not export the render API" >&2
    exit 1
fi
for flag in DYNAMIC_BASE NX_COMPAT; do
    if ! grep -qw "$flag" <<< "$dump"; then
        echo "error: libmpv-2.dll is not marked $flag" >&2
        exit 1
    fi
done

# version_of MACRO...: the values of the compiler's macros, joined by dots.
version_of() {
    printf '#include <_mingw_mac.h>\n%s\n' "$*" | "$host-gcc-posix" -E -P - | tail -n 1 | tr -s ' ' '.'
}
# Ubuntu's MinGW-w64 GCC calls itself 13.0.0 whatever its release: the
# package versions, if dpkg installed them, say which it is.
gcc_version=$(version_of __GNUC__)
mingw_version=$(version_of __MINGW64_VERSION_MAJOR __MINGW64_VERSION_MINOR __MINGW64_VERSION_BUGFIX)
toolchain=$(dpkg-query --show --showformat='  ${Package} ${Version}\n' gcc-mingw-w64-x86-64-posix \
    g++-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 mingw-w64-x86-64-dev 2> /dev/null || true)
cat > "$output/libmpv/LIBMPV.txt" << EOF
libmpv-2.dll is libmpv, the library form of the mpv media player
(https://mpv.io/), with these libraries linked into the one file:

  mpv 0.42.0             GPL-2.0-or-later
  FFmpeg 9.1             GPL-2.0-or-later, as built with --enable-gpl
  libplacebo ${placebo_tag#v}     LGPL-2.1-or-later; its OpenGL loader, which
                         glad generates from the Khronos registry, is under
                         (WTFPL OR CC0-1.0) AND Apache-2.0
  libass 0.17.5          ISC
  FreeType 2.14.3        FreeType License or GPL-2.0-or-later
  HarfBuzz 14.2.0        MIT
  FriBidi 1.0.16         LGPL-2.1-or-later
  dav1d 1.5.5            BSD-2-Clause
  uchardet 0.0.8         MPL-1.1, GPL-2.0-or-later or LGPL-2.1-or-later
  libxml2 2.15.4         MIT
  zlib-ng 2.3.3          Zlib
  GNU libiconv 1.19      LGPL-2.1-or-later

and the runtime of the compiler that built it, GCC $gcc_version for
MinGW-w64 $mingw_version, under the GCC Runtime Library Exception and the
MinGW-w64 runtime's own licenses.

The licenses folder next to this file holds their license texts: each
library's as its sources give them, and the compiler runtime's in the
copyright files of Ubuntu's packages of it.

Irys Player comes with it under the GNU General Public License, version 3
or later, which the licenses above allow.

Irys Player's packaging/windows/build-libmpv.sh built it. The sources it was
built from, with that script, are attached to the GitHub release this
package comes from, in the archive whose name ends in -windows-sources.tar.
EOF

# license FOLDER ARCHIVE FILE...: copies the license texts FILE..., paths
# inside the source archive, to licenses/FOLDER.
licenses=$output/libmpv/licenses
license() {
    local folder=$licenses/$1 archive=$2 top=${2%.tar.*}
    shift 2
    mkdir -p "$folder"
    tar -xf "$downloads/$archive" -C "$folder" --strip-components=1 -- "${@/#/$top/}"
}
license mpv mpv-0.42.0.tar.gz Copyright LICENSE.GPL LICENSE.LGPL
license FFmpeg ffmpeg-9.1.tar.xz LICENSE.md COPYING.GPLv2 COPYING.LGPLv2.1
# With the OpenGL loader that glad generates, and fast_float, which
# libplacebo compiles in to read numbers.
license libplacebo "libplacebo-$placebo_tag.tar.xz" LICENSE 3rdparty/glad/LICENSE \
    3rdparty/fast_float/LICENSE-APACHE 3rdparty/fast_float/LICENSE-BOOST 3rdparty/fast_float/LICENSE-MIT
license libass libass-0.17.5.tar.xz COPYING
license FreeType freetype-2.14.3.tar.xz LICENSE.TXT docs/FTL.TXT docs/GPLv2.TXT
# With Microsoft's notice for the Universal Shaping Engine's tables.
license HarfBuzz harfbuzz-14.2.0.tar.xz COPYING src/ms-use/COPYING
license FriBidi fribidi-1.0.16.tar.xz COPYING
license dav1d dav1d-1.5.5.tar.xz COPYING
license uchardet uchardet-0.0.8.tar.xz COPYING
license libxml2 libxml2-2.15.4.tar.xz Copyright
license zlib-ng zlib-ng-2.3.3.tar.gz LICENSE.md
license libiconv libiconv-1.19.tar.gz COPYING.LIB
# The C runtime and winpthreads come from MinGW-w64, libgcc and libstdc++
# from GCC: the copyright files of their packages hold the license texts.
for runtime in MinGW-w64:mingw-w64-x86-64-dev GCC:gcc-mingw-w64-base; do
    copyright=/usr/share/doc/${runtime#*:}/copyright
    if [ ! -f "$copyright" ]; then
        echo "error: $copyright is missing: install the packages named at the top of $0" >&2
        exit 1
    fi
    mkdir -p "$licenses/${runtime%%:*}"
    cp -- "$copyright" "$licenses/${runtime%%:*}/copyright"
done

# The sources: the archives as downloaded, libplacebo as packed above, and
# this script, which builds the same library from them.
name=libmpv-sources
dir=$work/$name
rm -rf -- "$dir"
mkdir -p "$dir/downloads"
cp -- "$script" "$dir/build-libmpv.sh"
while read -r file _; do
    [ -z "$file" ] || cp -- "$downloads/$file" "$dir/downloads/"
done <<< "$archives"
cp -- "$downloads/libplacebo-$placebo_tag.tar.xz" "$dir/downloads/"
system_name=$(. /etc/os-release && echo "$PRETTY_NAME")
cat > "$dir/README.txt" << EOF
Sources of libmpv-2.dll in the Windows packages of Irys Player

libmpv-2.dll is mpv's library, with FFmpeg and the other libraries it needs
linked into the one file. This archive holds what it was built from:

  build-libmpv.sh  the script that built it, which names every source with
                   its SHA-256, or its commit, and how each was built
  downloads/       the source archives, as their projects publish them, and
                   libplacebo $placebo_tag with its submodules, packed from
                   Git at commit $placebo_commit

It was built on $system_name with GCC $gcc_version for MinGW-w64 $mingw_version,
meson $(meson --version), $(cmake --version | head -n 1), ninja $(ninja --version) and $(nasm -v | cut -d ' ' -f 1-3),
from these packages:

${toolchain:-  (not installed with dpkg)}

To build the same library, on Ubuntu 24.04 with the packages the script
names:

  IRYS_LIBMPV_DOWNLOADS=downloads ./build-libmpv.sh output

LIBMPV.txt, next to the library in the packages, lists the licenses, and
the licenses folder there holds their texts. Irys itself and the Rust
crates it builds with are in the archive whose name ends in -source.tar.xz,
attached to the same release.
EOF
tar --sort=name --owner=0 --group=0 --numeric-owner -C "$work" -cf "$output/$name.tar" "$name"
rm -rf -- "$dir"

ls -l "$dll" "$output/$name.tar"
echo "Wrote $output/libmpv and $output/$name.tar"
