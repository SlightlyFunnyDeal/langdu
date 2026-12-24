#!/bin/sh
# Fails if a module names one it must not: the libraries are platform-free,
# the client is free of any UI, and the libraries depend on each other one
# way, which is a claim review alone would let drift. It reads paths in the
# source, comments left out, so it sees `#[cfg(test)]` code too, but not what
# a dependency reaches on its own. Files not yet added count too. It also
# holds every source file to the size limit.
set -eu
set -f

# What every library is kept off: the frontends' framework, terminal, parser
# and audio device.
FRONTEND='bevy_[a-z_]+|plurimus|crossterm|ratatui[a-z_]*|winit|clap|rodio'
LIBRARIES='src/dictionary src/reader src/tts src/epub src/common'

failed=0

# The lines under the paths in `$2` that name a path starting with `$1`, as a
# prefix (`$1::`) or whole (`use $1;`).
named() {
  # shellcheck disable=SC2086
  git grep --untracked -nE "(^|[^:[:alnum:]_])($1)(::|[;,}[:space:]]|$)" -- $2 |
    grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true
}

forbid() {
  found=$(named "$1" "$2")
  if [ -n "$found" ]; then
    echo "$2 must not name $1:"
    echo "$found" | sed 's/^/  /'
    failed=1
  fi
}

forbid "$FRONTEND|crate::(client|ui|cli)" "$LIBRARIES"
# A grouped path, `crate::{tts::X}`, would slip past the rules below.
forbid 'crate::\{[^}]*' "$LIBRARIES"
# Nor may a library climb by `super::super`: from most of its files that
# is the crate root, which reaches every module. A module deep enough to
# climb within its own library names the path by `crate::` instead.
forbid 'super::super' "$LIBRARIES"
forbid 'super::\{[^}]*super' "$LIBRARIES"
# The client is what a frontend shares and an export runs with no screen.
forbid "$FRONTEND|crate::(ui|cli)" src/client
# The parser is the command's alone: everything else takes plain settings.
forbid clap "src :!src/cli"
# The libraries' own order: the dictionary under the reader, the reader
# under the book and the rules, the voice beside them all.
forbid 'crate::(reader|tts|epub|common)' src/dictionary
forbid 'crate::(tts|epub|common)' src/reader
forbid 'crate::(tts|common)' src/epub
forbid 'crate::(tts|epub)' src/common
forbid 'crate::(dictionary|reader|epub|common)' src/tts

# A file of more than 500 lines is split, not let past.
long=$(git ls-files --cached --others --exclude-standard -- '*.rs' |
  xargs -r wc -l | awk '$2 != "total" && $1 > 500 { print "  " $2 " (" $1 " lines)" }')
if [ -n "$long" ]; then
  echo "files past 500 lines:"
  echo "$long"
  failed=1
fi

exit "$failed"
