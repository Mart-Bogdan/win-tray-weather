#!/usr/bin/env bash
# Build a test icon whose every picture shows its own size as a number, in the same
# sizes as tray-weather.ico, so a screenshot shows which picture Windows picked and
# whether it was shrunk or enlarged (a "48" drawn 40 px wide was shrunk).
#
# Writes target/icon-test/test-sizes.ico, test-taskbar.ico and sheet.png (the
# application icon's pictures side by side). Not used by the build: to try them in the
# app, copy them over assets/icon/tray-weather.ico and taskbar.ico and rebuild, then run
# build_ico.sh to get the real ones back.
#
# Needs ImageMagick 7 (`magick`) and uv. Run from Git Bash: bash build_test_ico.sh
set -euo pipefail
cd "$(dirname "$0")"

OUT=../../target/icon-test
mkdir -p "$OUT"

# One color per size, so pictures are told apart even where the number is unreadable.
declare -A COLOR=(
  [256]="#6a1b9a" [96]="#c62828" [72]="#ef6c00" [64]="#9e9d24" [48]="#2e7d32"
  [40]="#00838f" [32]="#1565c0" [24]="#4527a0" [16]="#37474f"
)
SIZES=(256 96 72 64 48 40 32 24 16)

picture() { # size
  local s=$1 pt smooth=-antialias
  # Point size (pixels at ImageMagick's 72 dpi) so the number fills most of the width:
  # three digits for 256, two for the rest. Up to 24 px the text is drawn without
  # smoothing, which would otherwise smear the digits into a blur.
  if [ "$s" -ge 100 ]; then pt=$((s * 45 / 100)); else pt=$((s * 62 / 100)); fi
  if [ "$s" -le 24 ]; then smooth=+antialias; pt=$((s * 70 / 100)); fi
  magick -size "${s}x${s}" "xc:${COLOR[$s]}" $smooth -fill white -font Arial-Bold \
    -pointsize "$pt" -gravity center -annotate +0+0 "$s" -depth 8 -strip "PNG32:$OUT/$s.png"
}
for s in "${SIZES[@]}"; do picture "$s"; done

# The taskbar icon, in the same colors: besides the 72 px the dialog loads, it holds
# the taskbar button's own sizes (16, 24 and 36 px), so a screenshot shows whether the
# taskbar goes back to the resource for the size it needs or only scales the 72 px
# picture it was given. 36 px exists only here.
COLOR[36]="#ad1457"
TASKBAR_SIZES=(72 48 36 32 24 16)
picture 36
uv run pack_ico.py "$OUT/test-taskbar.ico" $(for s in "${TASKBAR_SIZES[@]}"; do echo "$OUT/$s.png"; done)

uv run pack_ico.py "$OUT/test-sizes.ico" $(for s in "${SIZES[@]}"; do echo "$OUT/$s.png"; done)
magick -background "#f0f0f0" $(for s in "${SIZES[@]}"; do echo "$OUT/$s.png"; done) \
  -gravity south +append -bordercolor "#f0f0f0" -border 8 "$OUT/sheet.png"
