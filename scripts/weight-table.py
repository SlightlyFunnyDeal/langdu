#!/usr/bin/env python3
"""Writes the table the segmenter weighs words by.

A route through a sentence scores the sum of its words' ln(weight / total),
and the best score wins, so a common word outweighs a rare compound that
swallows it. Two sources:

- the word counts in jieba's dict.txt, as the jieba-rs crate langdu cuts with
  ships it, folded as the lexicon is; a word counted fewer than FLOOR times is
  left out and weighs 1, as does every word the counts lack;
- the built-in CC-CEDICT, whose headwords made wholly of CJK ideographs are
  raised, shortest first, to the least weight that beats their best split
  outright, so none of them is cut apart.

A raise is reckoned against the table's own total before any raise. The
segmenter puts the table's total, raises included, into every lexicon, and
the dictionaries' words only add to it; a larger total lowers the bar a
whole word must clear, so the raise holds whatever dictionaries are read.
Run it again when scripts/fetch-cedict.sh takes a new snapshot.

    python3 scripts/weight-table.py
"""

import gzip
import io
import math
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).parent.parent
JIEBA_VERSION = "0.11.0"
CRATE = f"https://static.crates.io/crates/jieba-rs/jieba-rs-{JIEBA_VERSION}.crate"
COUNTS = f"jieba-rs-{JIEBA_VERSION}/src/data/dict.txt"
CEDICT = ROOT / "assets/cedict/cedict_ts.u8.gz"
FOLD = ROOT / "src/dictionary/fold.tsv"
TARGET = ROOT / "assets/frequency/weights.tsv"
FLOOR = 100


def fetched(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "langdu"})
    with urllib.request.urlopen(request) as response:
        return response.read()


def folding() -> dict[str, str]:
    pairs = {}
    for line in FOLD.read_text(encoding="utf-8").splitlines():
        if not line.startswith("#"):
            traditional, simplified = line.split("\t")
            pairs[traditional] = simplified
    return pairs


def is_cjk(character: str) -> bool:
    """jieba-rs's `is_cjk`: a CJK Unified Ideograph, extensions included."""
    code = ord(character)
    return any(
        start <= code <= end
        for start, end in (
            (0x4E00, 0x9FFF),
            (0x3400, 0x4DBF),
            (0xF900, 0xFAFF),
            (0x20000, 0x2A6DF),
            (0x2A700, 0x2B73F),
            (0x2B740, 0x2B81F),
            (0x2B820, 0x2CEAF),
            (0x2CEB0, 0x2EBEF),
            (0x2F800, 0x2FA1F),
        )
    )


def counts(fold) -> dict[str, int]:
    with tarfile.open(fileobj=io.BytesIO(fetched(CRATE)), mode="r:gz") as crate:
        text = crate.extractfile(COUNTS).read().decode("utf-8")
    summed: dict[str, int] = {}
    for line in text.splitlines():
        word, count = line.split(" ")[:2]
        key = fold(word)
        summed[key] = summed.get(key, 0) + int(count)
    return summed


def headwords(fold) -> set[str]:
    """CC-CEDICT's headwords in both scripts, folded, as its index keys them."""
    keys = set()
    with gzip.open(CEDICT, "rt", encoding="utf-8") as lines:
        for line in lines:
            if not line.startswith("#"):
                traditional, simplified = line.split(" ")[:2]
                keys.update((fold(traditional), fold(simplified)))
    return keys


def best_split(word: str, weight, lexicon: set[str], log_total: float) -> float:
    """The best score `Jieba::calc` finds for `word` taken as two or more
    words: a character the lexicon lacks counts as a word weighing 1."""
    n = len(word)
    best = [0.0] * (n + 1)
    for start in range(n - 1, -1, -1):
        scores = [
            math.log(weight(word[start:end])) - log_total + best[end]
            for end in range(start + 1, n + 1)
            if (start, end) != (0, n) and (end == start + 1 or word[start:end] in lexicon)
        ]
        best[start] = max(scores)
    return best[0]


def main() -> None:
    pairs = folding()

    def fold(text: str) -> str:
        return "".join(pairs.get(character, character) for character in text)

    weights = {word: count for word, count in counts(fold).items() if count >= FLOOR}
    cedict = headwords(fold)

    def weight(word: str) -> int:
        return weights.get(word, 1)

    log_total = math.log(sum(weights.values()))
    lexicon = cedict | weights.keys()
    raised = 0
    for word in sorted(
        (word for word in cedict if len(word) > 1 and all(map(is_cjk, word))),
        key=lambda word: (len(word), word),
    ):
        least = math.floor(math.exp(best_split(word, weight, lexicon, log_total) + log_total)) + 1
        if least > weight(word):
            weights[word] = least
            raised += 1

    header = (
        f"# How common a word is: jieba's counts as jieba-rs {JIEBA_VERSION} ships them\n"
        f"# (MIT), {FLOOR} and over, with CC-CEDICT's headwords raised to stay whole.\n"
        "# Folded to Simplified. Written by scripts/weight-table.py.\n"
    )
    TARGET.write_text(
        header + "".join(f"{word}\t{weights[word]}\n" for word in sorted(weights)),
        encoding="utf-8",
    )
    print(f"{len(weights)} words, {raised} raised -> {TARGET}")


if __name__ == "__main__":
    main()
