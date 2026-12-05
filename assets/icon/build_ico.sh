#!/usr/bin/env bash
# Build tray-weather.ico from ChatGPT's 2x2 icon sheet (chatgpt/output_final.png).
#
#   quadrant 1 (top left)     -> 256 px, reduced to a 256-color palette (quant.py)
#   quadrant 2 (top right)    -> 48 and 32 px
#   quadrant 3 (bottom left)  -> 24 px
#   quadrant 4 (bottom right) -> 16 px
#
# Each quadrant is trimmed to its icon and shrunk with ImageMagick; shrinking
# smooths the sheet's hard edges. The size PNGs go to sizes/, and pack_ico.py
# stores them unchanged as PNG entries in the .ico (read by Windows Vista+).
#
# Needs ImageMagick 7 (`magick`) and uv. Run from Git Bash: bash build_ico.sh
set -euo pipefail
cd "$(dirname "$0")"

SHEET=chatgpt/output_final.png
OUT=sizes
mkdir -p "$OUT"

W=$(magick "$SHEET" -format %w info:)
H=$((W / 2))
quad() { # n geometry
  magick "$SHEET" -crop "${H}x${H}$2" +repage -trim +repage "$OUT/quadrant$1.png"
}
quad 1 "+0+0"; quad 2 "+${H}+0"; quad 3 "+0+${H}"; quad 4 "+${H}+${H}"

size() { # source size
  magick "$1" -resize "${2}x${2}" -background none -gravity center \
    -extent "${2}x${2}" -depth 8 -strip "PNG32:$OUT/$2.png"
}
size "$OUT/quadrant1.png" 256
size "$OUT/quadrant2.png" 48
size "$OUT/quadrant2.png" 32
size "$OUT/quadrant3.png" 24
size "$OUT/quadrant4.png" 16
rm "$OUT"/quadrant?.png

# ImageMagick's -colors turns some half-transparent edge pixels into solid grey
# dots, so the 256-color reduction is done with Pillow instead.
uv run quant.py "$OUT/256.png" "$OUT/256_palette.png"

uv run pack_ico.py tray-weather.ico \
  "$OUT/256_palette.png" "$OUT/48.png" "$OUT/32.png" "$OUT/24.png" "$OUT/16.png"
