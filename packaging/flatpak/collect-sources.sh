#!/usr/bin/env bash
# Collects the sources of the libraries the Flatpak builds for Irys, as
# flatpak-builder downloaded them, to publish next to the bundle as the GPL
# and LGPL ask. Run it from the top of the repository, after building the
# Flatpak there with flatpak-builder:
#
#   packaging/flatpak/collect-sources.sh [output folder, default dist]
#
# It writes Irys-Player-<version>-flatpak-sources.tar there. The Rust crates
# are left out: the source archive (packaging/source-archive.sh) has them.
set -euo pipefail

output=$(realpath -m -- "${1:-dist}")
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name=Irys-Player-$version-flatpak-sources
manifest=packaging/flatpak/io.github.danindu05.IrysPlayer.yml
state=.flatpak-builder

if [ ! -d "$state/downloads" ]; then
    echo "error: $state/downloads is missing: build the Flatpak here first" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
dir=$work/$name
mkdir -p "$dir" "$output"
cp "$manifest" "$dir/"
# Each download sits in a folder named after its SHA-256, as the manifest
# gives it. Git sources are kept as copies of their repositories.
parts=(downloads)
if [ -d "$state/git" ]; then
    parts+=(git)
fi
tar -C "$state" --exclude='*.crate' -cf - "${parts[@]}" | tar -C "$dir" -xf -
find "$dir/downloads" -type d -empty -delete

# The modules the manifest builds besides Irys, for the README.
modules=$(sed -n 's/^  - name: //p' "$manifest" | grep -vx irys | paste -sd , | sed 's/,/, /g')

cat > "$dir/README.txt" << EOF
Sources for Irys-Player-$version-x86_64.flatpak

The bundle holds Irys Player and these modules, which its manifest builds:

  $modules

Everything else comes from the freedesktop runtime, which is installed
from Flathub and is not part of the bundle.

This archive has the sources the bundle was built from, as flatpak-builder
downloaded them:

  $(basename "$manifest")
                the manifest, which names every source with its address
                and SHA-256 or commit
  downloads/    release archives, each in a folder named after its SHA-256
  git/          copies of the Git repositories the manifest names

Irys itself and the Rust crates it builds with are in
Irys-Player-$version-source.tar.xz.
EOF

tar --sort=name --owner=0 --group=0 --numeric-owner -C "$work" -cf "$output/$name.tar" "$name"
echo "Wrote $output/$name.tar"
