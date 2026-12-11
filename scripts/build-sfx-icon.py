#!/usr/bin/env python3
"""Render the Windows ZIP self-extractor icon from its size-specific masters."""
from pathlib import Path
import argparse
import io
import os
import struct

from PIL import Image
from playwright.sync_api import sync_playwright

from brand_assets import ICO_SIZES

ROOT = Path(__file__).resolve().parents[1]
ARTWORK = ROOT / "design/assets/sfx"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    options = {}
    if executable := os.environ.get("XDZIP_CHROMIUM"):
        options["executable_path"] = executable
    entries, frames = [], []
    offset = 6 + 16 * len(ICO_SIZES)
    with sync_playwright() as driver:
        browser = driver.chromium.launch(**options)
        page = browser.new_page(device_scale_factor=1)
        page.route("**/*", lambda route: route.abort())
        try:
            for size in ICO_SIZES:
                profile = "tiny" if size <= 24 else "small" if size == 32 else "master"
                svg = (ARTWORK / f"xdzip-sfx-{profile}.svg").read_text(encoding="utf-8")
                page.set_viewport_size({"width": size, "height": size})
                page.set_content("<style>html,body{margin:0;background:transparent}"
                                 "svg{display:block;width:100vw;height:100vh}</style>" + svg)
                frame = io.BytesIO()
                with Image.open(io.BytesIO(page.screenshot(omit_background=True))) as image:
                    image.convert("RGBA").save(frame, format="PNG")
                payload = frame.getvalue()
                entries.append(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0,
                                           1, 32, len(payload), offset))
                frames.append(payload)
                offset += len(payload)
        finally:
            browser.close()
    args.output.write_bytes(struct.pack("<HHH", 0, 1, len(entries))
                            + b"".join(entries) + b"".join(frames))


if __name__ == "__main__":
    main()
