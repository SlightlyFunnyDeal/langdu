#!/usr/bin/env bash
# Refuses a release tag before anything is published, and writes its notes.
# Reads TAG, REPO (owner/name), TAGGER_EMAIL and NOTES (the notes file to
# write); GH_TOKEN is optional for a public repository.
set -euo pipefail

fail() { echo "::error::$*"; exit 1; }
api() {
  curl -fsSL -H "Accept: application/vnd.github+json" \
    ${GH_TOKEN:+-H "Authorization: Bearer $GH_TOKEN"} \
    "https://api.github.com/repos/$REPO/$1"
}

version=$(cargo metadata --no-deps --format-version 1 |
  jq -er '.packages[] | select(.name == "langdu") | .version')
[[ $TAG == "v$version" ]] || fail "tag $TAG does not match Cargo.toml's version $version"

ref=$(api "git/ref/tags/$TAG") || fail "no tag $TAG on GitHub"
[[ $(jq -r .object.type <<<"$ref") == tag ]] || fail "$TAG is a lightweight tag; push a signed one (git tag -s)"
tag=$(api "git/tags/$(jq -r .object.sha <<<"$ref")") || fail "cannot read the $TAG tag object"
[[ $(jq -r .verification.verified <<<"$tag") == true ]] ||
  fail "$TAG's signature is not verified: $(jq -r .verification.reason <<<"$tag")"
tagger=$(jq -r .tagger.email <<<"$tag")
[[ $tagger == "$TAGGER_EMAIL" ]] || fail "$TAG was tagged by $tagger, not $TAGGER_EMAIL"

commit=$(jq -r .object.sha <<<"$tag")
[[ $(git rev-parse HEAD) == "$commit" ]] || fail "the checkout is not $TAG's commit $commit"
git merge-base --is-ancestor "$commit" origin/main || fail "$TAG's commit $commit is not on main"

awk -v head="## [$version]" 'index($0, head) == 1 { on = 1; next } on && /^## / { exit } on' \
  CHANGELOG.md >"$NOTES"
grep -q '[^[:space:]]' "$NOTES" || fail "CHANGELOG.md has no ## [$version] section with notes"

echo "commit=$commit" >>"${GITHUB_OUTPUT:-/dev/null}"
echo "$TAG: version, signature, main and changelog all check out"
