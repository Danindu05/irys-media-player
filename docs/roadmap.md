# Roadmap

Where Irys Player is heading. Nothing here has a date or a version number
yet. What already works is listed in the [changelog](../CHANGELOG.md).

Reliable playback, speed and a calm interface come before new features: an
item moves up only once the ones before it work well.

## Next

- **File drops on Wayland**, once winit supports them.
- **Portable mode on Windows** without setting `IRYS_HOME`, for example
  triggered by a file next to `Irys.exe`.
- **Accessibility:** a full keyboard and screen reader review of every view.
- **Performance:** measure start-up time, memory use and seek latency, and
  publish the numbers with how they were measured.
- **Code signing** for Windows builds, when a certificate is available.
  Until then, release notes say that the builds are unsigned.

## Ideas for later

Taken from the original design brief. None of them is started:

- Timeline thumbnails while hovering the seek bar
- HDR tone mapping controls
- Video upscaling options
- An audio equalizer
- A-B loops and bookmarks
- Gapless playback for music
- Watch folders and next-episode detection
- Subtitle downloads, only with the user's explicit consent
- ARM64 Linux and Windows, and macOS

Suggestions are welcome as issues. See [CONTRIBUTING.md](../CONTRIBUTING.md).
