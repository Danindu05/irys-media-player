#!/usr/bin/env bash
# Writes the source archive of an Irys Player release: Irys at the commit
# that is checked out, with every Rust crate it builds with, so that it
# builds without a network connection. The packages hold Irys built from
# these sources. Run it from the top of the repository:
#
#   packaging/source-archive.sh [output folder, default dist]
#
# It writes Irys-Player-<version>-source.tar.xz there.
set -euo pipefail

output=$(realpath -m -- "${1:-dist}")
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
prefix=irys-player-$version
name=Irys-Player-$version-source

if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    echo "error: commit or stash the changes first: the archive holds the last commit" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$output"

git archive --format=tar --prefix="$prefix/" HEAD | tar -x -C "$work"
(
    cd "$work/$prefix"
    if [ -e .cargo/config.toml ]; then
        echo "error: .cargo/config.toml exists: merge the vendored sources into it by hand" >&2
        exit 1
    fi
    mkdir .cargo
    # cargo vendor prints the configuration that builds from the copies.
    cargo vendor --locked --versioned-dirs vendor > .cargo/config.toml
)

# The same commit gives the same files in the same order, owners and times.
mtime=$(git log -1 --format=%ct HEAD)
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$mtime" \
    -C "$work" -cf - "$prefix" | xz -T0 > "$output/$name.tar.xz"
echo "Wrote $output/$name.tar.xz"
