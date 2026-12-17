#!/usr/bin/env python3
"""Writes the license texts of the Rust crates in Irys Player, for its
packages to ship. Run it from a checkout, where cargo has the crates or can
download them:

    packaging/crate-licenses.py OUTPUT [TARGET]

TARGET is the Rust target the package is for, the host's by default. The
crates are those that the release build links into Irys for that target,
not those that only run while it builds: build scripts, procedural macros
and what they use. Each crate's license files are copied as the crate
publishes them. For a crate that publishes none, the standard text of each
license it names comes from packaging/licenses, or from LICENSE for the GPL
version 3. Texts that differ only in spacing are written once, with the
crates they belong to.
"""

import json
import re
import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STANDARD = ROOT / "packaging" / "licenses"
# License files, by name: LICENSE-MIT, COPYING, UNLICENSE, NOTICE and so on.
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
GPL_3 = {"GPL-3.0", "GPL-3.0-only", "GPL-3.0-or-later"}
WIDTH = 76


def run(*command):
    # Cargo writes UTF-8 whatever the system's code page, which is not
    # UTF-8 on most Windows systems.
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout


def host_target():
    for line in run("rustc", "-vV").splitlines():
        if line.startswith("host: "):
            return line[len("host: "):]
    sys.exit("error: rustc -vV did not name the host target")


def linked_crates(target):
    """The packages that the release build links into Irys for TARGET."""
    metadata = json.loads(
        run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target)
    )
    members = set(metadata["workspace_members"])
    packages = {(p["name"], p["version"]): p for p in metadata["packages"] if p["id"] not in members}
    tree = run(
        "cargo", "tree", "--locked", "--edges", "normal,no-proc-macro", "--target", target,
        "--prefix", "none", "--format", "{p}",
    )
    linked = {}
    for line in tree.splitlines():
        fields = line.split()
        if len(fields) >= 2:
            key = (fields[0], fields[1].removeprefix("v"))
            if key in packages:
                linked[key] = packages[key]
    return [linked[key] for key in sorted(linked)]


def license_files(package):
    """The license files a crate publishes."""
    folder = Path(package["manifest_path"]).parent
    found = []
    for entry in sorted(folder.iterdir()):
        if entry.is_file() and LICENSE_FILE.match(entry.name):
            found.append(entry)
        elif entry.is_dir() and entry.name.upper() == "LICENSES":
            found += sorted(path for path in entry.iterdir() if path.is_file())
    if package.get("license_file"):
        named = folder / package["license_file"]
        if named.is_file() and named.resolve() not in {path.resolve() for path in found}:
            found.append(named)
    return found


def standard_files(package):
    """The standard texts of the licenses a crate names, for one that
    publishes none."""
    expression = package.get("license") or ""
    ids = [
        token
        for token in re.findall(r"[A-Za-z0-9.+-]+", expression)
        if token not in {"OR", "AND", "WITH"} and not token.endswith("-exception")
    ]
    files, unknown = [], []
    for spdx in ids:
        path = ROOT / "LICENSE" if spdx in GPL_3 else STANDARD / f"{spdx}.txt"
        if path.is_file():
            if path not in files:
                files.append(path)
        elif not spdx.startswith("LicenseRef-"):
            unknown.append(spdx)
    # Every license is needed unless the crate offers a choice.
    choice = " OR " in expression or "/" in expression
    if not files or (unknown and not choice):
        sys.exit(
            f"error: {package['name']} {package['version']} publishes no license file, and there is no "
            f"standard text for {expression or 'its license'}: add it to packaging/licenses"
        )
    return files


def read(path):
    return path.read_text(encoding="utf-8", errors="replace").strip("\n") + "\n"


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(f"usage: {sys.argv[0]} OUTPUT [TARGET]")
    output = Path(sys.argv[1]).resolve()
    target = sys.argv[2] if len(sys.argv) == 3 else host_target()
    crates = linked_crates(target)

    # Group the texts: the same text, apart from spacing, is written once.
    groups = {}
    for crate in crates:
        name = f"{crate['name']} {crate['version']}"
        published = license_files(crate)
        for path in published or standard_files(crate):
            text = read(path)
            group = groups.setdefault(" ".join(text.split()), {"text": text, "files": {}})
            if published:
                label = path.relative_to(Path(crate["manifest_path"]).parent).as_posix()
            elif path.parent == STANDARD:
                label = f"the standard text of {path.stem}"
            else:
                label = "the GNU General Public License, version 3"
            group["files"].setdefault((label, not published), []).append(name)

    name_width = max(len(c["name"]) for c in crates)
    version_width = max(len(c["version"]) for c in crates)
    lines = [
        "Rust crates in Irys Player",
        "",
        *textwrap.wrap(
            f"Irys Player for {target} is built with these {len(crates)} Rust crates, each under "
            "the license that its Cargo.toml names. Their license texts follow, as the crates "
            "publish them. For a crate that publishes none, the standard text of each license it "
            "names is given instead. Irys uses Slint, which is offered under several licenses, "
            "under the GNU General Public License, version 3.",
            WIDTH,
        ),
        "",
    ]
    for crate in crates:
        license = crate.get("license") or "see its license file"
        lines.append(f"{crate['name']:<{name_width}}  {crate['version']:<{version_width}}  {license}".rstrip())
    lines += ["", "", "License texts", "============="]
    for group in sorted(groups.values(), key=lambda g: sorted(g["files"].values())[0]):
        lines.append("")
        for (label, standard), names in sorted(group["files"].items(), key=lambda item: item[1]):
            if standard:
                verb = "publishes" if len(names) == 1 else "publish"
                heading = f"{label}, for {', '.join(names)}, which {verb} no license file:"
            else:
                heading = f"{label} of {', '.join(names)}:"
            lines += textwrap.wrap(heading, WIDTH, break_on_hyphens=False)
        lines += ["-" * WIDTH, "", group["text"].rstrip("\n"), "", "=" * WIDTH]

    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"Wrote the licenses of {len(crates)} crates for {target}, in {len(groups)} texts, to {output}")


if __name__ == "__main__":
    main()
