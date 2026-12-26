#!/bin/sh
# Fails if a module names one it must not: the libraries are platform-free,
# the client is free of any UI, and the libraries depend on each other one
# way, which is a claim review alone would let drift. It reads paths in the
# source, comments left out, so it sees `#[cfg(test)]` code too, but not what
# a dependency reaches on its own. Files not yet added count too. It also
# holds the files a reader keeps to the one module that reads and writes
# them, the threads that answer later to the one that starts them and the
# clock to the one a browser has, tests left out, and every source file to
# the size limit.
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

# Fails, saying `$1` over the lines in `$2`, if there are any.
report() {
  if [ -n "$2" ]; then
    echo "$1:"
    echo "$2" | sed 's/^/  /'
    failed=1
  fi
}

forbid() {
  report "$2 must not name $1" "$(named "$1" "$2")"
}

forbid "$FRONTEND|crate::(client|ui|cli|web)" "$LIBRARIES"
# A grouped path, `crate::{tts::X}`, would slip past the rules below.
forbid 'crate::\{[^}]*' "$LIBRARIES"
# Nor may a library climb by `super::super`: from most of its files that
# is the crate root, which reaches every module. A module deep enough to
# climb within its own library names the path by `crate::` instead.
forbid 'super::super' "$LIBRARIES"
forbid 'super::\{[^}]*super' "$LIBRARIES"
# The client is what a frontend shares and an export runs with no screen.
forbid "$FRONTEND|crate::(ui|cli|web)" src/client
# Each of the two ways in names the interface, which names neither.
forbid 'crate::(cli|web)' src/ui
forbid 'crate::web' src/cli
forbid 'crate::cli' src/web
# The parser is the command's alone: everything else takes plain settings.
forbid clap "src :!src/cli"
# The libraries' own order: the dictionary under the reader, the reader
# under the book and the rules, the voice beside them all.
forbid 'crate::(reader|tts|epub|common)' src/dictionary
forbid 'crate::(tts|epub|common)' src/reader
forbid 'crate::(tts|common)' src/epub
forbid 'crate::(tts|epub)' src/common
forbid 'crate::(dictionary|reader|epub|common)' src/tts

# The lines of the client, the interface and the page that match `$1`, but for the
# files under the paths in `$2`, tests, and comments. A test module written in
# its file is its last item, so a file is read up to there.
reached() {
  # shellcheck disable=SC2086
  git ls-files --cached --others --exclude-standard -- \
    'src/client/*.rs' 'src/ui/*.rs' 'src/web/*.rs' $(printf ' :!%s' $2) \
    ':!*/tests/*' ':!*/tests.rs' ':!*/fixtures.rs' ':!*/round_trip.rs' \
    ':!src/ui/test_harness*' |
    xargs -r awk '
      FNR == 1 { is_test = is_past = 0 }
      is_test && /^mod [a-z_]+ \{/ { is_past = 1 }
      is_past { next }
      { is_test = /^#\[cfg\(test\)\]$/ }
      !/^[[:space:]]*\/\// { print FILENAME ":" FNR ":" $0 }' |
    grep -E "$1" || true
}

# What only one place may do is done through it: `$1` finds it, `$2` is where
# it is allowed, `$3` says what to use.
only_through() {
  report "$3" "$(reached "$1" "$2")"
}

# What a reader keeps goes through one module. The rest are the voices and
# what is fetched, too large to hold; the clips; what is written for others,
# the export and an import being staged; and the machine itself.
only_through \
  '(^|[^[:alnum:]_])(std::fs|fs::|File::|OpenOptions)|std::path::absolute|\.(exists|try_exists|is_file|is_dir|metadata|symlink_metadata|canonicalize|read_dir)\(\)' \
  'src/client/files.rs src/client/files src/client/cache/disk.rs src/client/card.rs src/client/export
   src/client/fetch src/client/log.rs src/client/recordings
   src/client/shelf/staging/waiting.rs src/client/voice src/client/words/bundle.rs
   src/ui/desktop' \
  'a file is read and written through client::files'

# Work that answers later is started in one place too. The voice and the
# player each keep a thread for the session, a voice sample's is put down on
# one that answers nothing, and the dictionaries are read on threads that end
# before the call does.
only_through \
  '(^|[^[:alnum:]_])thread::(\{[^}]*)?(Builder|spawn|scope)' \
  'src/client/background.rs src/client/shelf/loading.rs src/client/voice
   src/ui/chrome/settings/picker/sampling.rs src/ui/desktop
   src/ui/voice/playback' \
  'work that answers later is started by client::background'

# std's clocks compile for a page of a browser and panic when they are read.
only_through \
  'std::time::(\{[^}]*)?(Instant|SystemTime)' \
  'src/client/voice/bench' \
  'the clock is read through web_time'

# A file of more than 500 lines is split, not let past.
long=$(git ls-files --cached --others --exclude-standard -- '*.rs' |
  xargs -r wc -l | awk '$2 != "total" && $1 > 500 { print $2 " (" $1 " lines)" }')
report "files past 500 lines" "$long"

exit "$failed"
