#!/usr/bin/env python3
"""Writes the table the dictionary module folds Traditional characters through.

The fold is a matching key, not a conversion: a text and a dictionary's
headwords go through it alike, so what matters is that a Traditional word
and its Simplified form fold to the same thing. Two pinned sources:

- OpenCC's TSCharacters, curated for conversion, so its first form is the
  one Simplified text writes;
- Unihan's kSimplifiedVariant, for the characters OpenCC leaves alone.

A character with several forms keeps the first that differs from it. The
table is closed, so a character it maps to is never itself mapped: folding
twice changes nothing.

    python3 scripts/fold-table.py
"""

import io
import urllib.request
import zipfile
from pathlib import Path

OPENCC_VERSION = "1.1.9"
OPENCC = (
    "https://raw.githubusercontent.com/BYVoid/OpenCC/"
    f"ver.{OPENCC_VERSION}/data/dictionary/TSCharacters.txt"
)
UNICODE_VERSION = "18.0.0"
UNIHAN = f"https://www.unicode.org/Public/{UNICODE_VERSION}/ucd/Unihan.zip"
FIELD = "kSimplifiedVariant"
TARGET = Path(__file__).parent.parent / "src/dictionary/fold.tsv"


def fetched(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "langdu"})
    with urllib.request.urlopen(request) as response:
        return response.read()


def first_differing(character: str, forms: list[str]):
    differing = [form for form in forms if form != character]
    return differing[0] if differing else None


def opencc() -> dict[str, str]:
    pairs = {}
    for line in fetched(OPENCC).decode("utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        character, forms = line.split("\t")
        form = first_differing(character, forms.split(" "))
        if form:
            pairs[character] = form
    return pairs


def code_point(code: str) -> str:
    return chr(int(code.removeprefix("U+").split("<")[0], 16))


def unihan() -> dict[str, str]:
    archive = zipfile.ZipFile(io.BytesIO(fetched(UNIHAN)))
    pairs = {}
    for line in archive.read("Unihan_Variants.txt").decode("utf-8").splitlines():
        if line.startswith("#") or f"\t{FIELD}\t" not in line:
            continue
        code, _, forms = line.split("\t")
        character = code_point(code)
        form = first_differing(character, [code_point(form) for form in forms.split()])
        if form:
            pairs[character] = form
    return pairs


def closed(pairs: dict[str, str]) -> dict[str, str]:
    result = {}
    for character, form in pairs.items():
        seen = {character}
        while form in pairs and form not in seen:
            seen.add(form)
            form = pairs[form]
        if form != character:
            result[character] = form
    return result


def main() -> None:
    pairs = unihan()
    pairs.update(opencc())
    rows = sorted(closed(pairs).items())
    header = (
        "# Traditional to Simplified, one character each: OpenCC "
        f"{OPENCC_VERSION}'s TSCharacters\n"
        f"# (Apache-2.0), then Unihan {UNICODE_VERSION}'s {FIELD} "
        "(Unicode License v3)\n"
        "# where OpenCC has none. Written by scripts/fold-table.py.\n"
    )
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    TARGET.write_text(header + "".join(f"{t}\t{s}\n" for t, s in rows), encoding="utf-8")
    print(f"{len(rows)} pairs -> {TARGET}")


if __name__ == "__main__":
    main()
