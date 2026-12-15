"""Builds crates/rf-app/assets/directlook.ico (and directlook.png) from the square DirectLook drawings on Linux.

Same machinery as make_icon_cairo.py (cairosvg, 8x supersampling, bitmap entries up to 128 px, a PNG at 256), with the
drawings of DirectLook: the blue square and the white square lens. Run after changing either SVG:

    python tools/make_directlook_icon.py
"""
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))
import make_icon_cairo as base  # noqa: E402  (the renderer and the .ico writer of the app's own icon)

BIG = os.path.join(base.ASSETS, "directlook.svg")
SMALL = os.path.join(base.ASSETS, "directlook-small.svg")


def main():
    images = [base.render(SMALL if s <= base.SMALL_MAX else BIG, s) for s in base.SIZES]
    images[-1].save(os.path.join(base.ASSETS, "directlook.png"))
    base.write_ico(images, os.path.join(base.ASSETS, "directlook.ico"))
    print("directlook.ico and directlook.png written:", ", ".join(f"{s}px" for s in base.SIZES))


if __name__ == "__main__":
    main()
