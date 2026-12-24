#!/bin/sh
# Packs audio-cmn's word and syllable recordings, at a pinned commit, into the
# one stored zip `langdu fetch recordings` downloads from a release: `hsk/`,
# `syllabs/` and upstream's README, which carries the credit CC BY-SA asks for.
# The MP3s go in unchanged. Entries are sorted and dated by the commit, so the
# same commit packs to the same bytes.
#
# Usage: scripts/pack-recordings.sh <out.zip>
set -eu
# A zip dates its entries in local time.
export TZ=UTC

REPOSITORY=https://github.com/hugolpz/audio-cmn.git
COMMIT=f759a0f18f27690742957619e1248ed91e9b3f2c
TIER=24k-abr

if [ $# -ne 1 ]; then
  echo "usage: $0 <out.zip>" >&2
  exit 2
fi
out=$(realpath -m "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Blobless and sparse: only the tier's two directories are downloaded, not the
# other tiers' 400 MB.
git clone --quiet --filter=blob:none --no-checkout --sparse "$REPOSITORY" "$work/audio-cmn"
cd "$work/audio-cmn"
git sparse-checkout set --no-cone "/$TIER/hsk/" "/$TIER/syllabs/" /README.md
git checkout --quiet "$COMMIT"

dated=$(git log -1 --format=%cI)
mv README.md "$TIER/"
cd "$TIER"
find hsk syllabs README.md -type f -exec touch -d "$dated" {} +
rm -f "$out"
find hsk syllabs README.md -type f | LC_ALL=C sort | zip -q -0 -X "$out" -@
echo "$out: $(unzip -Z1 "$out" | wc -l) files, $(du -h "$out" | cut -f1)"
