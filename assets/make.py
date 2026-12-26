#!/usr/bin/env python3
"""Ruztpi Scanner icon: original artwork on the 32x32 Ruztpi grid.

    python3 make.py        # writes scanner.svg, ruztpi-scanner-{16,32,48}.png and icon-{16,32}.argb

Needs cairosvg and Pillow. The .argb files are little-endian 0xAARRGGBB words (_NET_WM_ICON).
"""
import io, os
INK, R, G, GL, C, CD = '#3a1020', '#b8143c', '#3f8f3a', '#8ccb52', '#fff3dc', '#e0c8a8'
def r(x, y, w, h, f, rx=0): return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{f}"/>'
# A sheet of paper above a flatbed scanner with a leaf green light bar.
BODY = (r(7, 1, 18, 18, INK, 2) + r(9, 3, 14, 16, C) + r(11, 6, 10, 2, R) + r(11, 10, 10, 2, CD)
        + r(11, 14, 7, 2, CD) + r(1, 17, 30, 3, GL) + r(1, 20, 30, 11, INK, 3) + r(3, 22, 26, 7, CD, 2)
        + r(21, 24, 5, 3, G, 1) + r(6, 24, 10, 3, R, 1))

def render():
    import cairosvg
    from PIL import Image
    here = os.path.dirname(os.path.abspath(__file__))
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">{BODY}</svg>\n'
    open(f"{here}/scanner.svg", "w").write(svg)
    for n in (16, 32, 48):
        png = cairosvg.svg2png(bytestring=svg.encode(), output_width=n, output_height=n)
        open(f"{here}/ruztpi-scanner-{n}.png", "wb").write(png)
        if n < 48:
            rgba = Image.open(io.BytesIO(png)).convert("RGBA").tobytes()
            argb = bytearray(rgba)
            argb[0::4], argb[2::4] = rgba[2::4], rgba[0::4]
            open(f"{here}/icon-{n}.argb", "wb").write(argb)

if __name__ == "__main__":
    render()
