# Contributing to Irys Player

Thank you for helping. Bug reports, fixes, documentation and ideas are all
welcome. This guide explains how the project works so your change can go in
smoothly.

## Reporting a bug

Open an issue with:

- what you did, what you expected and what happened instead;
- your system: Linux distribution and desktop (and whether it runs X11 or
  Wayland), or Windows version;
- the libmpv version, shown under *Settings → About*;
- for playback problems, the codec and container, from the media information
  dialog (`I`);
- a log, as described in
  [docs/troubleshooting.md](docs/troubleshooting.md#collecting-a-log).

Please do not attach media files you do not have the right to share.

Report security problems privately through *Report a vulnerability* on the
repository's *Security* tab instead of in a public issue.

## Proposing a feature

Open an issue first and describe the problem it solves. Irys aims to stay
small and calm: reliable playback and a clear interface come before new
options, so not every good idea fits. The [roadmap](docs/roadmap.md) shows
what is planned.

## Making a change

1. Set up a build as described in [docs/building.md](docs/building.md).
2. Fork the repository and create a branch in your fork.
3. Make the change, with tests where the code can be tested.
4. Run the checks below until they pass.
5. Open a pull request against `main` that explains what changed and why, and
   how you tested it, including by hand for anything visible.

Keep each pull request to one topic. Large changes are easier to get right if
you open an issue to discuss the approach first.

### Checks

CI runs these on Linux and Windows, and they must pass:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Fix warnings rather than silencing them. When an `allow` is truly needed,
scope it as narrowly as possible and give the reason:
`#[allow(clippy::vec_box, reason = "…")]`.

### Commit messages

Irys uses [Conventional Commits](https://www.conventionalcommits.org/):

```text
<type>(<scope>): <what the commit does, in the imperative>
```

- **Types:** `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `style`
  (formatting and visual polish), `build`, `ci` and `chore`.
- **Scopes** name the area: `player`, `app`, `ui`, `settings`, `config`,
  `playlist`, `history`, `media-controls`, `cli`, `linux`, `windows` and so
  on. Leave the scope out when a change spans many areas.
- Write the summary in plain words, lower case, without a full stop, for
  example `fix(player): forget the previous file's title when the next one
  starts`.
- Keep commits small and focused; each should build and pass the tests.

## How the code is organised

[docs/architecture.md](docs/architecture.md) describes the threads, the data
flow and every module. The main rules:

- **The UI thread owns the state.** Other threads post closures to it with
  `slint::invoke_from_event_loop` and never touch `App` directly.
- **Slint draws, Rust decides.** No playback logic in `.slint` files. Rust
  pushes state into the globals in `ui/globals.slint`, and the interface
  reports intent through callbacks.
- **Colours and sizes come from `ui/theme.slint`.** Do not hard-code them in
  components.
- **Media input is untrusted.** Everything that names media goes through
  `player::media::Source`. Never pass user input to libmpv as options or
  commands.
- **libmpv stays locked down:** no user configuration, scripts, youtube-dl or
  other helpers.
- **Every `unsafe` block has a `// SAFETY:` comment** explaining why it is
  sound.

### Style

- `rustfmt.toml` sets the format; run `cargo fmt --all`.
- Modules start with a `//!` comment saying what they are for. Comments
  explain why, not what.
- Text in the interface is short and plain, in sentence case: "Open files in
  the running window", not "Open Files In Running Window".
- Icons come from
  [Fluent UI System Icons](assets/icons/README.md) (MIT). Add new ones to
  `assets/icons` and register them in `ui/icons.slint`.

### Tests

- Put pure logic (playlist rules, parsing, settings) where it can be tested
  without a window, and test it.
- Tests that need libmpv must skip themselves when it is missing, like the
  existing ones do (`skipping: …`).
- Tests generate the media they need (`src/test_support.rs`). Do not add
  third-party media files to the repository; `samples/` is ignored for local
  test files.

## Privacy

Irys sends nothing anywhere. Changes that add telemetry, analytics, update
checks or any other network access the user did not ask for will not be
accepted. Network addresses must be redacted (`player::media::redact_url`)
before they are logged, stored or shown outside the player.

## Dependencies and licensing

- Irys is licensed under GPL-3.0-or-later. By contributing, you agree that
  your contribution is licensed the same way.
- New dependencies must be under a license compatible with the GPL (MIT,
  Apache-2.0, BSD, ISC, Zlib, MPL-2.0 and similar). Add them sparingly, and
  mention them in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) if they
  change what it says.
- Do not copy code from other projects unless its license allows it, and
  credit it where you use it.

## Changelog

Add a line under *Unreleased* in [CHANGELOG.md](CHANGELOG.md) for every
change users will notice.
