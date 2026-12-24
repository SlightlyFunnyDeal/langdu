#!/usr/bin/env bash
# Installs a release's .deb or .rpm and starts both programs, as root in a
# distribution's bare image, from a checkout the package was copied into:
#
#   docker run --rm -v "$PWD:/langdu:ro" -w /langdu debian:13 \
#     .github/scripts/linux-smoke.sh langdu-x86_64-unknown-linux-gnu.deb
#
# Only what stands in for a desktop is added to it, so a library that neither
# that nor the package brings is a program that does not start.
set -euo pipefail

fail() { echo "::error::$*"; exit 1; }

package=$(realpath "$1")
case $package in
  *.deb)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install --yes "$package"
    apt-get install --yes --no-install-recommends xauth xvfb
    ;;
  *.rpm)
    dnf install --assumeyes "$package"
    dnf install --assumeyes --setopt=install_weak_deps=False \
      util-linux-script xorg-x11-server-Xvfb
    ;;
  *) fail "$package is neither a .deb nor an .rpm" ;;
esac

in_a_terminal() {
  script --quiet --command "stty rows 40 cols 120; exec langdu" /dev/null < <(sleep infinity)
}

in_a_window() { xvfb-run --auto-servernum langdu-desktop; }

# Runs $1 until it has drawn its first frame and gone on for five seconds. Its
# log must hold no error, as a panic is, and no frame Bevy had no texture for,
# which is at times a warning alone and leaves the window blank.
starts() {
  HOME=$(mktemp -d)
  export HOME
  local log=$HOME/.local/state/langdu/langdu.log
  "$1" >"$HOME/output" 2>&1 &
  local program=$!
  for _ in {1..60}; do
    if ! kill -0 "$program" 2>/dev/null || grep -qs "the first frame was drawn" "$log"; then break; fi
    sleep 1
  done
  sleep 5
  if kill -0 "$program" 2>/dev/null && grep -qs "the first frame was drawn" "$log" &&
    ! grep -qE " ERROR |swap chain texture" "$log"; then
    echo "langdu starts $1"
    return
  fi
  cat "$log" "$HOME/output" || true
  fail "langdu does not start $1"
}

langdu --version
starts in_a_terminal
starts in_a_window
