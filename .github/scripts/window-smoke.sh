#!/usr/bin/env bash
# Starts both programs from the folder a release packages for Windows or macOS,
# $1, on the machine that built it. RUNNER_OS says which of the two it is.
set -euo pipefail
source "$(dirname "$0")/starts.sh"

package=$1
case $RUNNER_OS in
  Windows)
    window=$package/langdu-desktop.exe
    log=$(cygpath "$LOCALAPPDATA")/langdu/state/langdu.log
    ;;
  macOS)
    window=$package/LangDu.app/Contents/MacOS/langdu-desktop
    log="$HOME/Library/Application Support/langdu/state/langdu.log"
    ;;
  *) fail "$RUNNER_OS has linux-smoke.sh" ;;
esac

in_a_window() { "$window"; }

"$package/langdu" --version
# A hosted Mac may have no graphics device, and then no window opens on it.
if [[ $RUNNER_OS == macOS ]]; then
  metal=$(swift -e 'import Metal; print(MTLCreateSystemDefaultDevice() != nil)')
  if [[ $metal != true ]]; then
    echo "::warning::this Mac has no Metal device, so the window was not started"
    exit
  fi
fi
starts in_a_window "$log"
