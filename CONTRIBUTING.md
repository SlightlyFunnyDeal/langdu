# Contributing

This page lists what a change needs before it can be merged.

## Before you start

[ARCHITECTURE.md](ARCHITECTURE.md) describes what langdu is meant to be: its
purpose, feature tiers, modules, and the three rules every change keeps. If your
change breaks one of those rules, or adds or removes a module or a feature tier,
open an issue or a draft pull request to discuss it before you build it. Any
Chinese you write into the project, in documentation, comments, interface text
or test fixtures, is in Traditional characters (繁體字).

## Setup

- Rustup installs the toolchain pinned in `rust-toolchain.toml` on your first
  build. The minimum-Rust check also needs `rustup toolchain install 1.97.1`,
  and the browser version's `rustup target add wasm32-unknown-unknown`.
- On Linux, the audio needs ALSA's headers: `libasound2-dev` on Debian and
  Ubuntu, `alsa-lib-devel` on Fedora.
- Optionally, run `git config core.hooksPath .githooks` to format staged
  Markdown with Biome when you commit.

## Checks

CI runs these commands. Run them before you ask for review:

```sh
cargo fmt --all -- --check
scripts/check-modules.sh
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps --document-private-items

cargo check --lib --target wasm32-unknown-unknown
cargo +1.97.1 check --all-features

npx -y @biomejs/biome@2.6.9 format .
typos
cargo deny check
cargo shear --deny-warnings
zizmor .github
```

Besides rustup, you need Node for `npx`, `typos-cli`, `cargo-deny`,
`cargo-shear` and [zizmor](https://docs.zizmor.sh). `scripts/check-modules.sh`
checks that no module names one the architecture's first rule keeps it from,
that a reader's files go through `client::files`, that work that answers later
is started by `client::background`, that the time comes from `web_time`, and
that no source file passes the size limit. CI also resolves the direct
dependencies at their lowest allowed versions, runs daily, and reports test
coverage without failing on it; `cargo cov` prints the same summary (it needs
`cargo-llvm-cov`).

A change in behaviour needs a test that fails without it.

### The browser version

`cargo check` says only that it compiles. After a change to it, build it and try
it in a browser:

```sh
scripts/build-web.sh target/site
python3 -m http.server --directory target/site
```

The build needs Linux's own `sed` and `realpath`, `woff2_compress`, `zip` and
the `wasm-bindgen` that `Cargo.lock` names, which the script tells you how to
install. Then `node .github/scripts/web-smoke.mjs target/site` runs the check a
release runs, in Chrome.

### The model-gated tests

The tests that load a voice, a dictionary or a real book are `#[ignore]`d. CI
does not run them; run the groups a change touches. A group can hold 25 GB, so
run each command alone, under a memory cap: on a machine without swap, running
out of memory can take the terminal with it. Each group is its own command,
since its voices stay loaded while it runs.

These tests read `models/` and `data/` in the checkout, both ignored by git,
while `langdu fetch` downloads into langdu's data directory:
`~/.local/share/langdu` on Linux. Fetch the voices, then link them into the
checkout:

```sh
cargo run --release -- fetch models kokoro primetts
mkdir -p models
ln -s ~/.local/share/langdu/models/* models/
```

The tests of fetched dictionaries read `data/moe`, `data/stardict` and
`data/terms`, and the test of the font pack `data/fonts`, linked the same way
from the data directory's `data/`. `cargo run -- fetch --help` lists every name.
A dictionary fetched is also added to the ones your own langdu looks words up
in.

Then run the groups you need:

```sh
export CAP="systemd-run --user --scope -p MemoryMax=36G -p MemorySwapMax=0"

# the engines, one group per command
$CAP cargo test --release tts::tests::parity:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::checkpoint:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::kokoro:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::primetts:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::translation:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::batching:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::memory:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::token_ids:: -- --ignored --test-threads=1
$CAP cargo test --release tts::tests::widened:: -- --ignored --test-threads=1

# the rest: the dictionaries, the export, the reader's own; a real book needs LANGDU_EPUB
$CAP cargo test --release -- --ignored --test-threads=1 --skip tts::tests:: --skip client::

# the voice, on a graphics device
$CAP cargo test --release client:: -- --ignored --test-threads=1 --skip ::bench::
```

## Commits and pull requests

Open one pull request per change. Pull requests are squash-merged, so the title
and description become the commit message on `main`.

Write the title as a
[conventional commit](https://www.conventionalcommits.org/):
`<type>(<scope>): <subject>`, where the type is one of `feat`, `fix`, `docs`,
`style`, `refactor`, `perf`, `test`, `chore`, `build` or `ci`.

If users will notice the change, add an entry to [CHANGELOG.md](CHANGELOG.md)
under `[Unreleased]`, in
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) form, saying what the
software now does differently. If your change alters an entry that hasn't been
released yet, edit that entry instead of adding one.

A pull request merges once the checks pass and every review conversation is
resolved. The maintainer merges it, squashed into one commit.

## License

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as in the [README](README.md#license), without any additional
terms or conditions.
