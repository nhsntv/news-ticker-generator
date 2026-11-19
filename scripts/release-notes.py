#!/usr/bin/env python3
"""Prints the CHANGELOG.md section for a version. Usage: release-notes.py 0.1.0"""
import sys, re, pathlib
ver = sys.argv[1].lstrip("v")
text = pathlib.Path("CHANGELOG.md").read_text(encoding="utf-8")
m = re.search(rf"^## \[?{re.escape(ver)}\]?.*?$(.*?)(?=^## |\Z)", text, re.S | re.M)
print((m.group(1).strip() if m else f"News Ticker Generator {ver}"))
