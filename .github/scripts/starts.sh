# Sourced by the scripts that start a released program.

fail() { echo "::error::$*"; exit 1; }

# Runs $1 until it has drawn its first frame and gone on for five seconds. Its
# log, at $2, must hold no error, as a panic is, and no frame Bevy had no
# texture for, which is at times a warning alone and leaves the window blank.
starts() {
  local log=$2 output
  output=$(mktemp)
  "$1" >"$output" 2>&1 &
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
  cat "$log" "$output" || true
  fail "langdu does not start $1"
}
