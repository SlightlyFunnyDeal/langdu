#!/bin/sh
# Draws langdu's icon, 朗 in WenKai on a vermilion seal, into the files the
# desktop entry, the packages and the Windows build take it from:
# assets/icon.svg, its glyph outlined so it draws with no font installed,
# assets/icon.png at 512 px, and assets/icon.ico. Run by hand after changing
# it; needs rsvg-convert (librsvg) and python3.
set -eu

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A fontconfig that sees the bundled WenKai alone, so the glyph is the one the
# window draws whatever fonts this machine has.
cat >"$work/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <dir>$PWD/assets/fonts/wenkai</dir>
  <cachedir>$work/cache</cachedir>
</fontconfig>
EOF
export FONTCONFIG_FILE="$work/fonts.conf"

cat >"$work/icon.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <rect x="16" y="16" width="480" height="480" rx="96" fill="#b8322b"/>
  <text x="256" y="256" font-family="LXGW WenKai Mono TC" font-weight="500"
    font-size="380" fill="#fbf3e4" text-anchor="middle"
    dominant-baseline="central">朗</text>
</svg>
EOF

rsvg-convert --format svg "$work/icon.svg" --output assets/icon.svg
rsvg-convert --width 512 --height 512 "$work/icon.svg" --output assets/icon.png
# The .ico's sizes, each drawn from the source: sharper than one picture
# scaled down.
sizes="16 32 48 256"
for size in $sizes; do
  rsvg-convert --width "$size" --height "$size" "$work/icon.svg" --output "$work/$size.png"
done
# An .ico of PNG pictures, which Windows reads since Vista: a 256 px bitmap
# would be 270 KB where its PNG is 12 KB.
# shellcheck disable=SC2086
python3 -I - "$work" assets/icon.ico $sizes <<'PY'
import struct
import sys

work, out, *sizes = sys.argv[1:]
sizes = [int(size) for size in sizes]
pictures = [open(f"{work}/{size}.png", "rb").read() for size in sizes]
offset = 6 + 16 * len(sizes)
with open(out, "wb") as ico:
    ico.write(struct.pack("<HHH", 0, 1, len(sizes)))
    for size, picture in zip(sizes, pictures):
        side = size % 256
        ico.write(struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(picture), offset))
        offset += len(picture)
    for picture in pictures:
        ico.write(picture)
PY
