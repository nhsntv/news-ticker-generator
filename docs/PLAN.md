# News Ticker Generator — plan

A native desktop app for building and exporting broadcast ticker graphics
(lower third, bug, crawl, logo). It is a formalized spin-off of the NTV
parametric broadcast board design.

## Stack

| Concern | Choice | Why |
|---|---|---|
| Language | Rust | Native speed, single small binary, memory safety, one codebase for Windows and macOS |
| UI | egui / eframe | Small, fast, immediate-mode, identical on both platforms |
| Rendering | tiny-skia (CPU) | Deterministic pixels: preview == export, renders headless for CLI and CI |
| Text | cosmic-text (rustybuzz shaping) + glyph outlines | Kerning, ligatures, complex scripts |
| Fonts | fontdb system fonts + Google Fonts catalog | Static instances downloaded on demand and cached |
| SVG logos | resvg / usvg | Vector logos stay sharp at any resolution |
| Encoding | ffmpeg sidecar (raw RGBA piped on stdin) + built-in PNG writer | Alpha codecs without linking ffmpeg |
| Project files | serde JSON (`.ntproj`), versioned | Diffable, migratable |
| Updates | cargo-packager updater, minisign-signed manifests on GitHub Releases | Verified in-place updates |

License: MIT OR Apache-2.0. Release builds bundle an LGPL ffmpeg; H.264/HEVC
use the OS hardware encoders (VideoToolbox on macOS, Media Foundation on
Windows). A user-supplied ffmpeg (e.g. with libx264) is used if configured.

## Workspace

```
crates/
  ntg-core     model, theme, configurations, timeline, keyframes, easing, timecode, parsers (no I/O)
  ntg-fonts    bundled fonts, system font discovery, Google Fonts catalog + download cache
  ntg-render   draws one frame at time t (tiny-skia)
  ntg-export   frame scheduler, PNG sequence, ffmpeg pipe, export presets, segment clips
  ntg-app      the editor (egui), auto-updater
  ntg-cli      headless rendering (`ntg render show.ntproj -o out.mov`)
```

## Rendering model

Four components, ported from the design at its exact geometry. **Every value
below is a parameter**; the numbers are the NTV theme defaults only.

- **Header / lower third**: tab (45 px) over panel (min 120 px, 5 px edge).
  Modes: headline (1–2 line auto-fit, optional subline, `Name / Role` byline
  with chip), speakers (1–4 cells, active highlight + equalizer, optional
  location block), chip only, none.
- **Bug**: tag bar (LIVE + pulsing dot), logo box (badge / text / none),
  rolling info line.
- **Crawl**: continuous scroll in px/s, separators, right-side tag.
- **Logo**: built-in NTV vector badge (editable gradient, season text, shadow)
  or any imported SVG / PNG / JPG.

Each component can be shown/hidden, positioned and scaled; every color,
font, weight, size, spacing, radius, edge and timing is editable. The set of
component *types* is fixed in v0.1.0 (custom elements are a v0.2 item).

Themes: NTV default (primary `#222E5F`, secondary `#C0C0C0`, light `#FFFFFF`,
Oswald / Roboto Condensed) with tones standard / inverted / silver.
Configurations: general, breaking, no header, segment, desk, sports, current
events, life, on location, ad break, clean feed, custom.

## Animation

- Easing: linear, hold, cubic-bezier (CSS-compatible, editable handles), named
  curves (sine/quad/cubic/quart/expo/back/elastic/bounce × in/out/in-out),
  spring.
- Keyframe tracks on animatable properties, each key carrying its easing.
- Transition presets from the design (wipe, slide, fade, text rise, tab rise,
  exit wipe, info roll) exposed as editable parameters.
- Timeline: timecode ruler, segment blocks, switch markers, keyframe tracks,
  curve editor.

Everything is a pure function of time: no timers. Scrubbing, preview and
export always agree.

## Switching configurations when times are unknown

- **A. Segment clips (in / loop / out)**, with the loop length solved so the
  crawl, bug info and headline queue all cycle seamlessly.
- **B. Timecode-locked crawl**: crawl position depends on absolute time, so
  separately exported clips line up when cut together.
- **C. Rundown** with estimated durations; moving a switch reflows the rest.
- D. (v0.2) Import NLE markers (Premiere CSV, FCPXML, Resolve EDL).
- E. (later) Live operator mode with hotkeys, recorded as keyframes, NDI out.

## Export

- Duration as `hh:mm:ss:ff`, `hh:mm:ss`, `hh:mm` (DF uses `;`), with frame count.
- Frame rates 23.976 / 24 / 25 / 29.97 / 30 / 47.952 / 48 / 50 / 59.94 / 60 /
  custom rational; drop-frame timecode for 29.97 and 59.94.
- Resolution presets (720p … 8K, vertical, square) or custom.
- Formats: ProRes 4444 / 4444 XQ (alpha, default), QuickTime Animation
  (alpha), PNG sequence (alpha), VP9 WebM (alpha), H.264 / HEVC (no alpha).
- Bitrate / CBR / VBR for codecs that use it; start timecode; in/out range;
  render queue; frames streamed to the encoder (constant memory).

## Auto-update (MVP)

- On launch (opt-out in settings) and from Help › Check for updates, the app
  fetches `latest.json` from the newest GitHub Release.
- The manifest and each platform archive are signed with minisign; the public
  key is compiled into the app and unsigned or tampered updates are rejected.
- The user sees version + notes and chooses Install now / Later / Skip this
  version. The app replaces itself and restarts.
- If the build has no signing key configured, the app only offers to open the
  release page (never installs unverified code).

## Tests

Unit tests, property tests, golden images (bundled fonts only, tolerant
compare), fuzz targets (project loader, text parsers), stress suites (10k crawl
items, 1 MB headline, emoji/RTL/CJK, 8K, 24 h durations, cancelled exports,
corrupt files), UI spam via egui_kittest, criterion benchmarks.

## CI / releases

- `ci.yml`: fmt, clippy, tests on Ubuntu, Windows, macOS.
- `release.yml` on `v*` tags: macOS `.app` in `.dmg` (Apple Silicon and Intel), Windows x64
  installer + portable zip, bundled LGPL ffmpeg, signed updater manifest,
  checksums, GitHub Release. Code signing / notarization activate when the
  secrets exist; otherwise builds are unsigned (see README).

## Future

- **Premiere Pro plugin**: a UXP panel that edits a ticker inside Premiere,
  calls the `ntg` renderer, and imports the result (or segment clips) straight
  into the project bin and timeline, reading sequence frame rate, resolution
  and markers automatically.
- **DaVinci Resolve plugin**: an OpenFX generator built on `ntg-render` so the
  ticker renders natively on the Resolve timeline in real time; plus a Resolve
  scripting / Workflow Integration panel for import and marker-driven switches.
- **NewBlue Captivate**: in order of preference: (1) drive Captivate through
  its documented data inputs / control API, (2) NDI output from live mode into
  Captivate, (3) clean-room study of the user's own saved templates for
  import/export only, after checking the EULA. No DRM or licensing bypass.
- Custom element types, marker import, live operator mode, NDI / Syphon /
  Spout output.
