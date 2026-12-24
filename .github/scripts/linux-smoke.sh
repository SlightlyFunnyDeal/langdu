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
source "$(dirname "$0")/starts.sh"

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

langdu --version
for way in in_a_terminal in_a_window; do
  HOME=$(mktemp -d)
  export HOME
  starts "$way" "$HOME/.local/state/langdu/langdu.log"
done
