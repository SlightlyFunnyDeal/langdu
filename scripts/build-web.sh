#!/bin/sh
# Builds LangDu's page into the directory `$1`, which any web server then
# serves as it is: the program, its font, the text it opens on and the files
# under web/. It needs woff2_compress, zip, and the wasm-bindgen that Cargo.lock
# names.
set -eu

out=${1:?'usage: scripts/build-web.sh OUT'}
cd "$(dirname "$0")/.."

version=$(cargo pkgid --locked wasm-bindgen | sed 's/.*@//')
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
  echo "wasm-bindgen $version is needed: cargo install --locked wasm-bindgen-cli@$version" >&2
  exit 1
fi

# Stripped of its symbols by wasm-bindgen instead, which reads some of them.
cargo rustc --locked --lib --crate-type cdylib --profile dist \
  --config 'profile.dist.strip="debuginfo"' --target wasm32-unknown-unknown
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')

rm -rf "$out"
mkdir -p "$out/pkg"
wasm-bindgen --target web --no-typescript --remove-name-section \
  --remove-producers-section --out-name langdu --out-dir "$out/pkg" \
  "$target/wasm32-unknown-unknown/dist/langdu.wasm"
cp web/index.html web/*.css web/*.js assets/icon.svg "$out"

scripts/pack-text.sh web/daodejing.txt "$out/daodejing.epub" 道德經 老子

# Sarasa, since the page's cells are measured by the full block, which WenKai
# has as wide as a character. The compressor writes beside what it reads.
cp assets/fonts/sarasa/SarasaMonoTC-Regular.ttf "$out/font.ttf"
cp assets/fonts/sarasa/LICENSE "$out/font-license.txt"
woff2_compress "$out/font.ttf"
rm "$out/font.ttf"

# The page is for one release, and says which.
release=$(cargo pkgid --locked | sed 's/.*[#@]//')
sed -i "s/0\.0\.0/$release/g" "$out/index.html"

program=$(wc -c < "$out/pkg/langdu_bg.wasm" | tr -d ' ')
sed -i "s/^const PROGRAM_BYTES = 0;/const PROGRAM_BYTES = $program;/" "$out/main.js"

# Each file is asked for by an address that changes with what the site holds,
# so a browser never runs an old script with a new program. The names the
# program imports by, a table in its script, stay as they are.
stamp=$(find "$out" -type f -exec sha256sum {} + | LC_ALL=C sort | awk '{ print $1 }' | sha256sum | cut -c1-12)
find "$out" -name '*.js' -o -name '*.html' -o -name '*.css' |
  xargs sed -i -E "/: import[0-9]+,/!s#([\"'])((\./|\.\./)?(pkg/)?[a-z_]+\.(js|css|svg|wasm|woff2|epub))\1#\1\2?v=$stamp\1#g"

grep -q "/v$release\"" "$out/index.html" &&
  grep -q "langdu_bg.wasm?v=$stamp" "$out/main.js" && ! grep -q 'PROGRAM_BYTES = 0;' "$out/main.js"
