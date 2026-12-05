# /// script
# dependencies = ["pillow"]
# ///
"""Reduce an RGBA PNG to a 256-color palette PNG that keeps partial transparency.

usage: uv run quant.py in.png out.png

No dithering: the icon is flat colors, and dithering only adds speckles.
"""
import sys

from PIL import Image

src, dst = sys.argv[1:3]
im = Image.open(src).convert("RGBA")
q = im.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
q.save(dst, optimize=True)
print(f"{dst}: {len(q.getpalette()) // 3} palette entries")
