#!/usr/bin/env bash
# Unzips a release's Windows or macOS file, $1, and starts both programs, on a
# hosted machine of that system, which RUNNER_OS names.
set -euo pipefail
source "$(dirname "$0")/starts.sh"

if [[ $RUNNER_OS == Windows ]]; then
  pwsh -Command Expand-Archive "$1" unzipped
  unzipped/langdu --version
  starts unzipped/langdu-desktop.exe "$(cygpath "$LOCALAPPDATA")/langdu/state/langdu.log"
else
  unzip -q "$1" -d unzipped
  folder=unzipped/$(basename "$1" .zip)
  "$folder/langdu" --version
  starts "$folder/LangDu.app/Contents/MacOS/langdu-desktop" \
    "$HOME/Library/Application Support/langdu/state/langdu.log"
fi
