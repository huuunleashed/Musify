#!/usr/bin/env python3
"""Build assets/musify.ico from the web app's 512 px icon (apps/web/public/icon-512.png).

One ICO holding 256/128/64/48/32/16 px images: Explorer, the taskbar and Alt+Tab each
pick the size they draw. Run after copying a new web icon; the generated .ico is committed
so a normal cargo build (build.rs + windres) never needs Python.
"""
import sys
from pathlib import Path

from PIL import Image

DESKTOP = Path(__file__).resolve().parent.parent
SOURCE = DESKTOP.parent / "web" / "public" / "icon-512.png"
OUT = DESKTOP / "assets" / "musify.ico"
SIZES = [(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (16, 16)]


def main() -> int:
    if not SOURCE.is_file():
        print(f"missing {SOURCE}", file=sys.stderr)
        return 1
    img = Image.open(SOURCE).convert("RGBA")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    img.save(OUT, format="ICO", sizes=SIZES)
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
