#!/usr/bin/env bash
# Builds the Irys Player AppImage: the release build of Irys with the system's
# libmpv and the libraries libmpv needs. Build it on the oldest distribution
# the AppImage should run on, from the top of the repository, after
# `cargo build --release`, with Python 3 installed:
#
#   packaging/linux/build-appimage.sh [output folder, default dist]
#
# Set LIBMPV to the libmpv to bundle if the system has several. linuxdeploy
# and the AppImage runtime are downloaded at pinned versions and checked
# against their SHA-256 digests.
set -euo pipefail

linuxdeploy_url=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
linuxdeploy_sha256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
app_id=io.github.danindu05.IrysPlayer

output=$(realpath -m -- "${1:-dist}")
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
libmpv=${LIBMPV:-$(/sbin/ldconfig -p | awk '/libmpv\.so\.[0-9]+ \(.*x86-64/ { print $NF; exit }')}

if [ ! -x target/release/irys ]; then
    echo "error: build Irys first, with cargo build --release" >&2
    exit 1
fi
if [ -z "$libmpv" ]; then
    echo "error: libmpv is not installed: install libmpv2 or libmpv1, or set LIBMPV" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# fetch URL SHA-256 FILE
fetch() {
    curl --fail --location --silent --show-error --retry 3 --output "$3" "$1"
    echo "$2  $3" | sha256sum --check --quiet --strict
    chmod +x "$3"
}
fetch "$linuxdeploy_url" "$linuxdeploy_sha256" "$work/linuxdeploy"
fetch "$runtime_url" "$runtime_sha256" "$work/runtime"

# linuxdeploy names icons after their files, which must match the desktop
# entry's Icon key.
mkdir -p "$work/icons" "$work/AppDir/usr/share/metainfo" "$work/AppDir/usr/share/doc/irys-player" "$output"
cp assets/logo/irys.svg "$work/icons/$app_id.svg"
cp assets/logo/png/irys-256.png "$work/icons/$app_id.png"
cp LICENSE README.md THIRD_PARTY_NOTICES.md "$work/AppDir/usr/share/doc/irys-player/"
packaging/crate-licenses.py "$work/AppDir/usr/share/doc/irys-player/rust-crates.txt"
# appimagetool only looks for AppStream data under its older name.
cp "data/$app_id.metainfo.xml" "$work/AppDir/usr/share/metainfo/$app_id.appdata.xml"

echo "Bundling $libmpv"
# The tools are AppImages themselves: extracting them avoids needing FUSE.
APPIMAGE_EXTRACT_AND_RUN=1 \
    LDAI_RUNTIME_FILE="$work/runtime" \
    LDAI_OUTPUT="$output/Irys-Player-$version-x86_64.AppImage" \
    LINUXDEPLOY_OUTPUT_VERSION="$version" \
    "$work/linuxdeploy" --appdir "$work/AppDir" \
    --executable target/release/irys \
    --library "$libmpv" \
    --desktop-file "data/$app_id.desktop" \
    --icon-file "$work/icons/$app_id.svg" \
    --icon-file "$work/icons/$app_id.png" \
    --output appimage
