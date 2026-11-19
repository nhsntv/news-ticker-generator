#!/usr/bin/env python3
"""Writes latest.json for the in-app updater (cargo-packager format).

Usage: make-update-manifest.py <version> <assets-dir> <download-base-url> <notes-file> <out>

Platforms are included only when a signature (.sig) exists next to the
update file, so unsigned builds never offer in-app installs.
"""
import json, sys, pathlib, datetime

version, assets, base, notes_file, out = sys.argv[1:6]
assets = pathlib.Path(assets)
notes = pathlib.Path(notes_file).read_text(encoding="utf-8").strip() if pathlib.Path(notes_file).exists() else ""

# (platform key, filename suffix, updater format)
targets = [
    ("macos-aarch64", "_macos_aarch64.app.tar.gz", "app"),
    ("macos-x86_64", "_macos_x86_64.app.tar.gz", "app"),
    ("windows-x86_64", "_windows_x64_setup.exe", "nsis"),
]
platforms = {}
for key, suffix, fmt in targets:
    for f in assets.glob(f"*{suffix}"):
        sig = f.with_name(f.name + ".sig")
        if sig.exists():
            platforms[key] = {"url": f"{base}/{f.name}", "signature": sig.read_text().strip(), "format": fmt}

manifest = {
    "version": version.lstrip("v"),
    "notes": notes,
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": platforms,
}
pathlib.Path(out).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
print(f"wrote {out} with {len(platforms)} signed platform(s)")
