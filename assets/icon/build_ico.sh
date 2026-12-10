#!/usr/bin/env bash
# Build the exe's icons from ChatGPT's 2x2 icon sheet (chatgpt/output_final.png):
#
#   tray-weather.ico, the application icon:
#   quadrant 1 (top left)     -> 256, 96, 72, 64, 48 and 40 px; 64 px and up are
#                                reduced to a 256-color palette (quant.py)
#   quadrant 2 (top right)    -> 32 px (the sun with separate rays)
#   quadrant 3 (bottom left)  -> 24 px
#   quadrant 4 (bottom right) -> 16 px
#
#   taskbar.ico, the About dialog's large icon, which the taskbar button shows:
#   one 72 px picture, from quadrant 2 like the 32 px one. See TASKBAR_ICON_PX in
#   src/about.rs for why 72 px.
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

size() { # source size [output name]
  magick "$1" -resize "${2}x${2}" -background none -gravity center \
    -extent "${2}x${2}" -depth 8 -strip "PNG32:$OUT/${3:-$2}.png"
}
# Sizes the About dialog loads besides the usual ones: its logo is 72 px at 150% and
# 96 px at 200%, its title-bar icon 40 px at 250%. With them in the file nothing is
# shrunk from 256 px at run time, and other programs that load these sizes (64 px is
# the large icon at 200%) get them as they are.
for s in 256 96 72 64 48 40; do size "$OUT/quadrant1.png" $s; done
size "$OUT/quadrant2.png" 32
size "$OUT/quadrant2.png" 72 taskbar72
size "$OUT/quadrant3.png" 24
size "$OUT/quadrant4.png" 16
rm "$OUT"/quadrant?.png

# 64 px and up are reduced to a 256-color palette, which roughly halves their size;
# smaller ones stay full color, where every edge pixel counts. ImageMagick's -colors
# turns some half-transparent edge pixels into solid gray dots, so the reduction is
# done with Pillow instead.
for s in 256 96 72 64 taskbar72; do uv run quant.py "$OUT/$s.png" "$OUT/${s}_palette.png"; done

uv run pack_ico.py tray-weather.ico \
  "$OUT/256_palette.png" "$OUT/96_palette.png" "$OUT/72_palette.png" "$OUT/64_palette.png" \
  "$OUT/48.png" "$OUT/40.png" "$OUT/32.png" "$OUT/24.png" "$OUT/16.png"
uv run pack_ico.py taskbar.ico "$OUT/taskbar72_palette.png"
