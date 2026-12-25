# Releasing

A release's workflow publishes the package to crates.io and attaches the
binaries for Linux, Windows and macOS and the `.deb` and `.rpm` packages to a
GitHub Release. A breaking change bumps the major version.

1. **Refresh what is pinned.** `scripts/check-pins.sh` says which of the sources
   pinned at a commit have moved past it; those pinned by checksum alone are
   checked by hand. A new pin needs the
   [model-gated tests](CONTRIBUTING.md#the-model-gated-tests) again.
   `scripts/fetch-cedict.sh` takes a new CC-CEDICT; run
   `scripts/weight-table.py` and `scripts/readings-table.py` after it. A changed
   WenKai or Sarasa under `assets/fonts/` needs a new font pack: raise the
   number in `FONTS`, push that `fonts-N` tag, and pin the zip its workflow
   releases.
2. **Release branch.** On `chore/release-x.y.z`, rename `## [Unreleased]` in
   `CHANGELOG.md` to `## [x.y.z] - YYYY-MM-DD`, with a note or the release is
   refused, and open a new empty `## [Unreleased]` above it. Set the `version`
   in `Cargo.toml`, then run `cargo check` so `Cargo.lock` records it - the
   release build is `--locked`. Open a pull request.
3. **Rehearse the release.** Once the pull request's CI is green, run
   `.github/workflows/release.yml` by hand from its branch. It builds and
   packages every target, installs the `.deb` and `.rpm` (on ARM the `.deb`
   alone) and starts both programs from them, opens the window on Windows and on
   macOS, and, without a tag, publishes nothing. CI builds on Linux alone, so
   this is where a build that fails on Windows or macOS is caught: fix it on the
   branch and run it again. Then merge onto a `main` that has not moved since
   the branch left it, so that what is tagged is what was rehearsed. Nothing
   after this step can be taken back.
4. **Tag the merge commit and push the tag:**

   ```sh
   git tag -s vx.y.z -m vx.y.z
   git push origin vx.y.z
   ```

   The tag runs `.github/workflows/release.yml`. It goes on only if the tag is
   `v` and the package's version, is signed by the maintainer, and points at a
   commit on `main`, if the changelog has notes for the version, and if none of
   its dependencies has been yanked or has a RustSec advisory that `deny.toml`
   does not ignore: a vulnerability, or a crate unmaintained or unsound. It then
   builds and starts everything as the rehearsal did, publishes the package to
   crates.io with a short-lived token that only the `crates-io` environment
   gets, attests each file, and creates the GitHub Release with the changelog's
   section as its notes.

   If the push started no run, run the workflow by hand from the tag ("Use
   workflow from" the tag). A failed run can be rerun whole until `publish`
   has succeeded. After that, rerun only the failed jobs: crates.io refuses the
   same version twice.
