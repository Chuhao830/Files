"""Builds crates/rf-app/assets/files.ico (and files.png) from the SVG logo on Linux.

Same idea as tools/make_icon.py (which needs Chrome or Edge): every size is rendered from the vector, never downscaled
from another size. files.svg is used for 32 px and up, files-small.svg (lighter body, larger bolt, no glow) for
16-24 px, which is what the taskbar and Explorer show. This one draws with cairosvg, supersampled 8x and reduced with
Lanczos, so it runs where no browser is installed:

    pip install cairosvg pillow
    python tools/make_icon_cairo.py
"""
import io
import os
import struct

import cairosvg
from PIL import Image

ASSETS = os.path.join(os.path.dirname(__file__), "..", "crates", "rf-app", "assets")
BIG = os.path.join(ASSETS, "files.svg")
SMALL = os.path.join(ASSETS, "files-small.svg")
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
SMALL_MAX = 24


def render(svg, size):
    ss = 4 if size >= 256 else 8
    png = cairosvg.svg2png(url=svg, output_width=size * ss, output_height=size * ss)
    return Image.open(io.BytesIO(png)).convert("RGBA").resize((size, size), Image.LANCZOS)


def dib(image):
    """One 32-bit bitmap as Windows reads it in an .ico (BGRA rows bottom up, then the 1-bit mask).

    Pillow writes every size of an .ico as PNG. Explorer, the taskbar and the notification area take a PNG of 256 px, and
    older paths want a bitmap, so 128 px and down are written as bitmaps here, as the logo shipped before did."""
    w, h = image.size
    rows = bytearray()
    px = image.load()
    for y in range(h - 1, -1, -1):
        for x in range(w):
            r, g, b, a = px[x, y]
            rows += bytes((b, g, r, a))
    mask_row = ((w + 31) // 32) * 4
    mask = bytes(mask_row * h)
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, len(rows) + len(mask), 0, 0, 0, 0)
    return header + bytes(rows) + mask


def write_ico(images, path, png_from=256):
    entries, blobs = [], bytearray()
    offset = 6 + 16 * len(images)
    for image in images:
        size = image.size[0]
        blob = None
        if size >= png_from:
            buf = io.BytesIO()
            image.save(buf, format="PNG")
            blob = buf.getvalue()
        else:
            blob = dib(image)
        entries.append(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset + len(blobs)))
        blobs += blob
    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, len(images)) + b"".join(entries) + bytes(blobs))


def main():
    images = [render(SMALL if s <= SMALL_MAX else BIG, s) for s in SIZES]
    images[-1].save(os.path.join(ASSETS, "files.png"))
    write_ico(images, os.path.join(ASSETS, "files.ico"))
    print("files.ico and files.png written:", ", ".join(f"{s}px" for s in SIZES))


if __name__ == "__main__":
    main()
