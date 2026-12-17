#!/usr/bin/env bash
# Collects the sources of what the AppImage holds besides Irys: the source
# packages of its libraries, at the versions it was built with, and the
# AppImage runtime, to publish next to it as the GPL and LGPL ask. Run it
# on the machine that built the AppImage, from the top of the repository,
# after build-appimage.sh:
#
#   packaging/linux/appimage-sources.sh [folder with the AppImage, default dist]
#
# It writes Irys-Player-<version>-appimage-sources.tar to the same folder.
# A source package comes from the system's deb-src entries when they have
# that version, and from Launchpad, which keeps every version, otherwise.
set -euo pipefail

# The runtime build-appimage.sh puts in the AppImage, type2-runtime's
# 20251108 release, and the libfuse release its build links in, with the
# SHA-256 its build script checks.
runtime_repository=https://github.com/AppImage/type2-runtime
runtime_commit=dd6cebedcbddde9c82f89b011e8e1d40b6e43868
libfuse_url=https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz
libfuse_sha256=70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0
launchpad=https://launchpad.net/ubuntu/+archive/primary/+sourcefiles
libdir=/usr/lib/x86_64-linux-gnu

output=$(realpath -m -- "${1:-dist}")
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
appimage=$output/Irys-Player-$version-x86_64.AppImage
name=Irys-Player-$version-appimage-sources

if [ ! -f "$appimage" ]; then
    echo "error: $appimage is missing: run build-appimage.sh first" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
dir=$work/$name
mkdir -p "$dir/packages" "$dir/runtime"
(cd "$work" && "$appimage" --appimage-extract > /dev/null)
bundled=$work/squashfs-root/usr/lib

# fetch URL FILE [SHA-256]
fetch() {
    curl --fail --location --silent --show-error --retry 3 --output "$2" "$1" < /dev/null
    if [ -n "${3:-}" ]; then
        echo "$3  $2" | sha256sum --check --quiet --strict
    fi
}

# The package each library came from: the system's file of the same name,
# followed through links, as some (libblas.so.3, for one) are alternatives.
# linuxdeploy puts every library in usr/lib, also those it found in a
# subfolder, such as pulseaudio/libpulsecommon. dpkg may know the file
# under /lib or under /usr/lib.
printf 'Library\tPackage\tVersion\tSource\tSource version\n' > "$dir/libraries.tsv"
while IFS= read -r -d '' library; do
    relative=${library#"$bundled/"}
    system=$libdir/$relative
    if [ ! -e "$system" ]; then
        system=$(find "$libdir" -mindepth 2 -name "${relative##*/}" \( -type f -o -type l \) 2> /dev/null || true)
    fi
    if [ "$(printf '%s' "$system" | grep -c '^')" -ne 1 ] || ! system=$(realpath -e -- "$system"); then
        echo "error: the system has no single file for $relative: ${system//$'\n'/ }" >&2
        exit 1
    fi
    owners=$(dpkg-query --search "*${system#/usr}" 2> /dev/null | grep -v '^diversion ' |
        sed -n 's/: \/.*//p' | tr ',' '\n' | sed 's/^ *//' | sort -u) || true
    if [ "$(printf '%s' "$owners" | grep -c '^')" -ne 1 ]; then
        echo "error: $system belongs to no package, or to several: ${owners//$'\n'/ }" >&2
        exit 1
    fi
    printf '%s\t%s\n' "$relative" "$(dpkg-query --show \
        --showformat='${binary:Package}\t${Version}\t${source:Package}\t${source:Version}' "$owners")" \
        >> "$dir/libraries.tsv"
done < <(find "$bundled" -name '*.so*' \( -type f -o -type l \) -print0 | sort -z)

# Each source package once.
tail -n +2 "$dir/libraries.tsv" | cut -f 4,5 | sort -u > "$work/sources.tsv"
while IFS=$'\t' read -r source source_version; do
    if (cd "$dir/packages" && apt-get source --download-only --quiet "$source=$source_version") \
        < /dev/null > "$work/apt.log" 2>&1; then
        continue
    fi
    echo "$source $source_version is not in the deb-src entries: downloading it from Launchpad"
    base=$launchpad/$source/$source_version
    dsc=${source}_${source_version#*:}.dsc
    fetch "$base/$dsc" "$dir/packages/$dsc"
    # The files the .dsc lists, each checked against the SHA-256 it gives.
    awk '/^Checksums-Sha256:/ { listing = 1; next } listing && /^ / { print $1, $3; next } { listing = 0 }' \
        "$dir/packages/$dsc" | while read -r sha256 file; do
        fetch "$base/$file" "$dir/packages/$file" "$sha256"
    done
done < "$work/sources.tsv"

# The runtime at the commit of its release, and libfuse.
git init --quiet "$work/runtime.git"
git -C "$work/runtime.git" fetch --quiet --depth 1 "$runtime_repository" "$runtime_commit"
git -C "$work/runtime.git" archive --format=tar.gz --prefix="type2-runtime-$runtime_commit/" \
    --output="$dir/runtime/type2-runtime-$runtime_commit.tar.gz" FETCH_HEAD
fetch "$libfuse_url" "$dir/runtime/${libfuse_url##*/}" "$libfuse_sha256"

system_name=$(. /etc/os-release && echo "$PRETTY_NAME")
cat > "$dir/README.txt" << EOF
Sources for Irys-Player-$version-x86_64.AppImage

The AppImage holds Irys Player, the libmpv of the system it was built on
($system_name) with the libraries libmpv needs from that system, and the
AppImage runtime that starts it. This archive has their sources:

  libraries.tsv  each library in the AppImage, the package it was copied
                 from and that package's source package, with versions
  packages/      those source packages; unpack one with
                 dpkg-source -x <package>_<version>.dsc
  runtime/       the AppImage runtime, type2-runtime at commit
                 $runtime_commit,
                 and the libfuse release its build links in after applying
                 patches/libfuse from the runtime's source; the runtime's
                 build scripts name the other libraries it links in

Irys itself and the Rust crates it builds with are in
Irys-Player-$version-source.tar.xz.
EOF

tar --sort=name --owner=0 --group=0 --numeric-owner -C "$work" -cf "$output/$name.tar" "$name"
echo "$(($(wc -l < "$dir/libraries.tsv") - 1)) libraries from $(wc -l < "$work/sources.tsv") source packages"
echo "Wrote $output/$name.tar"
