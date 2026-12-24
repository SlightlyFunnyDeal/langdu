#!/bin/sh
# Lists every repository langdu fetches from at a pinned commit: the pin, the
# repository's head beside it, and whether the head has moved. It never edits a
# pin, since a moved one needs the parity tests rerun. Run it by hand before a
# release; it needs git and the network.
#
# Usage: scripts/check-pins.sh
set -eu
cd "$(dirname "$0")/.."

pins() {
  # Hugging Face, one commit a repository in its URLs.
  grep -rhoE 'huggingface\.co/[^/"]+/[^/"]+/resolve/[0-9a-f]{40}' src |
    sed -E 's#^(huggingface\.co/[^/]+/[^/]+)/resolve/#https://\1 #'
  # The dictionaries on GitHub, each `github!(` followed by its repository and
  # its commit on the next two lines.
  awk '/github!\($/ { getline repo; getline commit
         gsub(/[ ",]/, "", repo); gsub(/[ ",]/, "", commit)
         print "https://github.com/" repo " " commit }' \
    src/client/fetch/manifest/dictionaries.rs
  # The recordings, packed from a pinned commit.
  printf '%s %s\n' \
    "$(sed -n 's/^REPOSITORY=//p' scripts/pack-recordings.sh)" \
    "$(sed -n 's/^COMMIT=//p' scripts/pack-recordings.sh)"
}

pins | sort -u | while read -r repo pin; do
  head=$(git ls-remote "$repo" HEAD 2>/dev/null | cut -f1)
  if [ -z "$head" ]; then
    mark=unreachable
  elif [ "$head" = "$pin" ]; then
    mark=same
  else
    mark=moved
  fi
  printf '%-11s %s\n            pin  %s\n            head %s\n' \
    "$mark" "$repo" "$pin" "${head:--}"
done
