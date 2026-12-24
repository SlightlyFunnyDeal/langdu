#!/usr/bin/env bash
# Unzips a release's Windows or macOS file, $1, and starts both programs, on a
# hosted machine of that system, which RUNNER_OS names.
set -euo pipefail
source "$(dirname "$0")/starts.sh"

unzip -q "$1" -d unzipped
if [[ $RUNNER_OS == Windows ]]; then
  unzipped/langdu --version
  starts unzipped/langdu-desktop.exe "$(cygpath "$LOCALAPPDATA")/langdu/state/langdu.log"
  exit
fi

folder=unzipped/$(basename "$1" .zip)
"$folder/langdu" --version
# A hosted Mac may have no graphics device, and then no window opens on it.
metal=$(swift -e 'import Metal; print(MTLCreateSystemDefaultDevice() != nil)')
if [[ $metal == true ]]; then
  starts "$folder/LangDu.app/Contents/MacOS/langdu-desktop" \
    "$HOME/Library/Application Support/langdu/state/langdu.log"
else
  echo "::warning::this Mac has no Metal device, so the window was not started"
fi
