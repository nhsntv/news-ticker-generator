# Third-party notices

News Ticker Generator is licensed under MIT OR Apache-2.0. It includes or
bundles the following third-party components.

## FFmpeg

Release builds include a separate `ffmpeg` executable, built from unmodified
FFmpeg sources with `--disable-gpl --disable-nonfree` and licensed under the
GNU Lesser General Public License v2.1 or later (see `FFMPEG-LICENSE.txt` next
to it). The app runs it as a separate process. Source code:
https://ffmpeg.org/releases/ (macOS builds: version and options in
`scripts/build-ffmpeg.sh`). Windows builds use the LGPL build from
https://github.com/BtbN/FFmpeg-Builds. You can replace the bundled ffmpeg with
any build via Settings.

libvpx (BSD 3-Clause, https://chromium.googlesource.com/webm/libvpx) is linked
into the bundled ffmpeg.

## Fonts

Oswald, Roboto Condensed and Fredoka are licensed under the SIL Open Font
License 1.1. The full license texts are in `crates/ntg-fonts/fonts/` and shown
in the app under Help › About.

## Rust crates

The app is built from open-source Rust crates (egui, eframe, tiny-skia, resvg,
cosmic-text, and others) under MIT, Apache-2.0, BSD, Zlib, ISC or similar
permissive licenses. `cargo about` or `cargo license` lists every crate and
its license for a given build.
