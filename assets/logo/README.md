# Irys logo

An original mark: a six-blade camera aperture whose opening holds a play
symbol. Blue tones follow the Midnight Blue theme, lit from the top left.

| File | Use |
| --- | --- |
| `irys.svg` | Master artwork (48 px and larger) |
| `irys-small.svg` | Simplified artwork for 16–32 px: wider opening, bolder gaps |
| `png/irys-<size>.png` | Rendered sizes for Linux icon themes and packaging |
| `irys.ico` | Windows icon (16–256 px) |

Regenerate the PNG and ICO files after editing either SVG:

```sh
cargo run -p irys-icon-gen -- assets/logo/irys.svg assets/logo/irys-small.svg assets/logo
```

The logo is part of Irys Player and is licensed with it (GPL-3.0-or-later).
