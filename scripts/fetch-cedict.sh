#!/bin/sh
# Takes a new snapshot of CC-CEDICT, the dictionary built into langdu: MDBG's
# gzipped export, kept as it is downloaded. Run by hand before a release; the
# About tab shows the snapshot's date, which its header carries. Run
# scripts/weight-table.py after it, whose weights raise the snapshot's words,
# and scripts/readings-table.py, whose rows are the readings it lists later.
set -eu

URL=https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz
OUT=assets/cedict/cedict_ts.u8.gz
# Anything far short of the 120,000-odd entries is a cut-off download.
FEWEST_LINES=100000

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl --fail --location --silent --show-error --output "$work/cedict.gz" "$URL"
lines=$(gzip -dc "$work/cedict.gz" | wc -l)
if [ "$lines" -lt "$FEWEST_LINES" ]; then
  echo "only $lines lines: not a whole CC-CEDICT" >&2
  exit 1
fi
dated=$(gzip -dc "$work/cedict.gz" | grep -m1 '^#! date=' || true)
if [ -z "$dated" ]; then
  echo "no '#! date=' line in its header" >&2
  exit 1
fi
mv "$work/cedict.gz" "$OUT"
echo "$OUT: $lines lines, ${dated#\#! date=}"
