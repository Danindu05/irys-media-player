# Security policy

## Reporting a problem

Please report security problems privately, not in a public issue: open the
repository's **Security** tab and choose **Report a vulnerability**. Only you
and the maintainers can see the report until a fix is out.

Please include:

- the Irys Player version (`irys --version`) and how you installed it: the
  installer, the ZIP, the `.deb`, the AppImage, the Flatpak or a build from
  source;
- the operating system and its version;
- how to trigger the problem, and what happens then.

If a media file triggers it, attach the file only if you have the right to
share it. A small file made with FFmpeg often shows the same problem.

## What to report

- A media file, playlist, subtitle or network address that makes Irys run
  code, read or write files, or reach the network beyond the media that was
  opened.
- Crashes on crafted files. Problems inside FFmpeg or libmpv belong upstream
  too; Irys updates the copies it ships once they have a fix.
- Private data leaking: addresses or file paths shown unredacted in logs,
  media information or the history, or network requests Irys makes on its
  own.
- Problems in the packages: the installer, the ZIP, the `.deb`, the AppImage
  or the Flatpak.

How Irys handles media, addresses and logs is described in
[docs/architecture.md](docs/architecture.md#security-and-privacy).

## Versions

Fixes go into the next release. Older releases are not updated.
