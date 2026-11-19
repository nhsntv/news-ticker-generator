# News Ticker Generator

A native desktop app for building broadcast ticker graphics (lower third, bug,
crawl and logo) and exporting them with transparency for Premiere Pro,
DaVinci Resolve, Final Cut or any other editor.

It is a formalized spin-off of the NTV parametric broadcast board: the same
look, every value editable, and NLE-grade export.

- **Parametric.** Every color, font, size, spacing, radius, edge and timing is
  a setting. Fonts come from your system or Google Fonts.
- **Configurations.** General, breaking, desk, sports, correspondent on
  location, ad break, clean feed and more, switched over time with a rundown.
- **Motion.** Wipe, slide, fade or cut transitions as editable keyframes, with
  CSS cubic-bezier, named curves, springs and steps.
- **Export.** ProRes 4444 with alpha by default; also QuickTime Animation, PNG
  sequence, VP9 with alpha, H.264 and HEVC. Any frame rate including 29.97 and
  59.94 drop frame, duration in timecode, resolutions up to 8K, bitrate
  control.
- **Unknown switch times.** Export *in / loop / out* clips per segment and
  stretch the loop in your editor as long as you need.
- **Fast and small.** Written in Rust; renders a 1080p frame in about 5 ms.

## Install

Download the latest release from the
[Releases page](https://github.com/nhsntv/news-ticker-generator/releases/latest):

| Platform | File |
|---|---|
| macOS (Apple Silicon) | `NewsTickerGenerator_<version>_macos_aarch64.dmg` |
| macOS (Intel) | `NewsTickerGenerator_<version>_macos_x86_64.dmg` |
| Windows | `NewsTickerGenerator_<version>_windows_x64_setup.exe` (or the `.msi` / portable `.zip`) |

ffmpeg (LGPL build) is included. The app checks for updates on launch, and you
can turn that off in Settings.

**Unsigned builds.** Until code-signing certificates are configured for the
project, macOS and Windows will warn the first time you open the app.

- macOS: right-click the app › Open, or run
  `xattr -dr com.apple.quarantine "/Applications/News Ticker Generator.app"`.
- Windows: SmartScreen › More info › Run anyway.

## Using it

1. Pick a **configuration** on the left (General, Breaking, Desk…) and edit its
   text on the **Content** tab. Headlines go one per line as
   `Tab | Headline | Subline`. Write the subline as `Name / Role` to get a
   byline. Speakers go one per line as `Name | Role`.
2. Change colors, fonts and sizes on the **Look** tab, and timing and
   transitions on the **Motion** tab.
3. Build a **rundown**: the order of configurations and how long each runs.
   Drag segment ends on the timeline, or type durations in timecode.
4. **Export** (Ctrl/Cmd+E): choose the format, resolution, frame rate,
   duration and bitrate, as in an NLE export dialog.

Shortcuts: Space play/pause · J/K/L · ←/→ one frame · Shift+←/→ one second ·
Home/End · I/O set in/out · Ctrl/Cmd+Z undo · Ctrl/Cmd+Shift+Z redo ·
Ctrl/Cmd+S save.

### When you don't know the switch times yet

- **In / loop / out clips** (Export › Files): each segment becomes three
  files. Cut the *in* clip where the segment starts, stretch or repeat the
  *loop* as long as needed, and end with the *out* clip. Loop lengths are
  solved so the crawl, bug info, live dot and headline queue all repeat
  seamlessly. Any timing that had to change slightly is listed in the notes.
- **Timecode-locked crawl**: the crawl's position depends only on timeline
  time, so separately exported pieces line up when cut together.
- **Estimated rundown**: type your best guesses; moving one switch reflows the
  rest.

## Command line

```bash
ntg new show.ntproj
```

```bash
ntg render show.ntproj -o show.mov --format prores --fps 29.97df --duration 00:01:00;00 --size 1920x1080
```

```bash
ntg render show.ntproj -o clips/show --clips
```

```bash
ntg still show.ntproj --at 00:00:05:00 -o frame.png
```

```bash
ntg fonts --search bebas
```

Run `ntg render --help` for every option (bitrate, rate control, two-pass,
range, start timecode, background color, threads, ffmpeg path).

## Building from source

Rust 1.88 or newer:

```bash
cargo run --release -p ntg-app
```

On Linux you also need `libxkbcommon-dev libwayland-dev libfontconfig1-dev libgtk-3-dev`.

Workspace layout:

| Crate | Purpose |
|---|---|
| `ntg-core` | Model, presets, timecode, easing, keyframes, time evaluation, loop planner (no I/O) |
| `ntg-fonts` | Bundled fonts, system fonts, Google Fonts catalog and download cache |
| `ntg-render` | Frame renderer (tiny-skia), shared by preview and export |
| `ntg-export` | Parallel rendering, ffmpeg pipe, PNG sequences, segment clips |
| `ntg-cli` | The `ntg` command |
| `ntg-app` | The editor (egui) and auto-updater |

## Tests

```bash
cargo test --workspace
```

```bash
cargo test --workspace --release -- --ignored stress
```

```bash
cargo bench -p ntg-render
```

- Unit and property tests (timecode round trips, parsers, easing, project
  loading on random input).
- Golden images for 20 reference frames (`UPDATE_GOLDEN=1` to refresh after an
  intentional visual change).
- End-to-end exports checked with ffprobe (alpha pixel format, frame count,
  frame rate, timecode).
- UI tests that drive the editor headlessly, including undo/redo and selection
  spam and hostile text (RTL, emoji, megabyte strings).
- Stress tests: 10,000 crawl items, 8K frames, extreme theme values, 24-hour
  rundowns.
- Fuzz targets in `fuzz/` (`cargo +nightly fuzz run project_json`).

## Releasing

1. Update the version in `Cargo.toml` (workspace) and in
   `[package.metadata.packager]` in `crates/ntg-app/Cargo.toml`, and add a
   `CHANGELOG.md` section.
2. Push a tag: `git tag v0.1.0 && git push origin v0.1.0`. The **Release**
   workflow builds macOS (Apple Silicon and Intel) and Windows installers and
   publishes a GitHub Release with checksums and the update manifest.

To build installers without publishing, run the Release workflow manually from
the Actions tab; the files appear as workflow artifacts.

### One-time setup for signed updates

In-app installs are only offered for releases signed with your update key:

```bash
cargo install cargo-packager --locked
```

```bash
cargo packager signer generate
```

- Add the **private key** as the repository secret
  `CARGO_PACKAGER_SIGN_PRIVATE_KEY` (and its password, if any, as
  `CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD`).
- Add the **public key** as the repository *variable* `NTG_UPDATER_PUBKEY`.
  It's compiled into the app and used to verify downloads.

Without these, releases still publish and the app still notices new versions,
but it links to the release page instead of installing.

### Optional: code signing

- macOS: secrets `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD`,
  `APPLE_SIGNING_IDENTITY`, and for notarization `APPLE_ID`, `APPLE_PASSWORD`
  (app-specific password), `APPLE_TEAM_ID`.
- Windows: Authenticode signing isn't wired up yet; add a `sign-command` under
  `[package.metadata.packager.windows]` when a certificate is available.

## Roadmap

See [docs/PLAN.md](docs/PLAN.md). Highlights: a Premiere Pro (UXP) panel and a
DaVinci Resolve OpenFX generator to make tickers directly inside the NLE, NLE
marker import, a live operator mode with NDI output, and NewBlue Captivate
interoperability.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT) at your option. Bundled third-party components are listed
in [THIRD_PARTY.md](THIRD_PARTY.md).
