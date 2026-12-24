#!/bin/sh
# Packs the window's two text faces, WenKai and Sarasa, with their licences,
# into the one zip `langdu fetch fonts` downloads from a release. Entries are
# sorted and dated alike, so one `zip` packs the same faces to the same bytes;
# another may compress them otherwise, so what langdu pins is the checksum of
# the released file.
#
# Usage: scripts/pack-fonts.sh <out.zip>
set -eu
# A zip dates its entries in local time.
export TZ=UTC

if [ $# -ne 1 ]; then
  echo "usage: $0 <out.zip>" >&2
  exit 2
fi
out=$(realpath -m "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cd "$(dirname "$0")/../assets/fonts"
cp -R sarasa wenkai "$work"
cd "$work"
find sarasa wenkai -type f -exec touch -d 2000-01-01T00:00:00Z {} +
rm -f "$out"
find sarasa wenkai -type f | LC_ALL=C sort | zip -q -9 -X "$out" -@
echo "$out: $(unzip -Z1 "$out" | wc -l) files, $(du -h "$out" | cut -f1)"
