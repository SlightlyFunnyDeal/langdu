#!/usr/bin/env python3
"""Writes the table of how a character, or a word, is commonly read.

CC-CEDICT lists a headword's readings in the alphabetical order of their
pinyin, so the first is often a rare one: 上 is shang3 before shang4. This
writes the common reading of each headword whose first is another:

- of a character with several readings, Unihan's kMandarin, where CC-CEDICT
  has it too;
- of the characters and words in COMMON, the one given there. A character is
  there because it is read otherwise alone than kMandarin says, a word
  because nothing else tells its two readings apart.

A row for a Traditional headword is written for its Simplified form as well,
unless that is a Traditional headword itself: 瞭 is not how 了 is read.
Run it again when scripts/fetch-cedict.sh takes a new snapshot.

    python3 scripts/readings-table.py
"""

import gzip
import io
import unicodedata
import urllib.request
import zipfile
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).parent.parent
UNICODE_VERSION = "18.0.0"
UNIHAN = f"https://www.unicode.org/Public/{UNICODE_VERSION}/ucd/Unihan.zip"
FIELD = "kMandarin"
CEDICT = ROOT / "assets/cedict/cedict_ts.u8.gz"
TARGET = ROOT / "assets/readings/common.tsv"

COMMON = {
    "著": "zhe5",
    "得": "de5",
    "啦": "la5",
    "為": "wei2",
    "爲": "wei2",
    "長": "chang2",
    "祇": "zhi3",
    "剋": "ke4",
    "瞭": "liao3",
    "徵": "zheng1",
    "乾": "gan1",
    "東西": "dong1 xi5",
    "地方": "di4 fang5",
    "便宜": "pian2 yi5",
    "重點": "zhong4 dian3",
    "結果": "jie2 guo3",
    "多少": "duo1 shao5",
    "告訴": "gao4 su5",
    "人家": "ren2 jia5",
    "故事": "gu4 shi5",
    "妻子": "qi1 zi5",
    "小子": "xiao3 zi5",
    "大夫": "dai4 fu5",
    "大爺": "da4 ye5",
    "媳婦": "xi2 fu5",
    "好處": "hao3 chu5",
    "生意": "sheng1 yi5",
    "本事": "ben3 shi5",
    "工夫": "gong1 fu5",
    "得罪": "de2 zui5",
    "教授": "jiao4 shou4",
    "教學": "jiao4 xue2",
    "教會": "jiao4 hui4",
    "分子": "fen1 zi3",
    "正當": "zheng4 dang4",
    "較差": "jiao4 cha4",
    "所長": "suo3 zhang3",
}

TONES = {"\u0304": "1", "\u0301": "2", "\u030c": "3", "\u0300": "4"}


def fetched(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "langdu"})
    with urllib.request.urlopen(request) as response:
        return response.read()


def numbered(marked: str) -> str:
    """`nǚ` as CC-CEDICT writes it, `nu:3`."""
    tone = "5"
    letters = ""
    for letter in unicodedata.normalize("NFD", marked):
        if letter in TONES:
            tone = TONES[letter]
        else:
            letters += ":" if letter == "\u0308" else letter
    return letters + tone


def unihan() -> dict[str, str]:
    """Each character's customary reading in mainland Chinese, which is the
    first where it gives two."""
    archive = zipfile.ZipFile(io.BytesIO(fetched(UNIHAN)))
    readings = {}
    for line in archive.read("Unihan_Readings.txt").decode("utf-8").splitlines():
        if not line.startswith("#") and f"\t{FIELD}\t" in line:
            code, _, marked = line.split("\t")
            readings[chr(int(code.removeprefix("U+"), 16))] = numbered(marked.split()[0])
    return readings


def cedict() -> tuple[dict[str, list[str]], dict[str, str]]:
    """Each headword's readings in the order listed, and the Simplified form
    of each Traditional one."""
    readings = defaultdict(list)
    simplified_of = {}
    with gzip.open(CEDICT, "rt", encoding="utf-8") as lines:
        for line in lines:
            if line.startswith("#"):
                continue
            traditional, simplified = line.split(" ")[:2]
            reading = line[line.index("[") + 1 : line.index("]")]
            for headword in {traditional, simplified}:
                readings[headword].append(reading)
            simplified_of.setdefault(traditional, simplified)
    return readings, simplified_of


def first(readings: list[str]) -> str:
    """The reading the reader takes with no table: the first, a common
    word's before a proper noun's."""
    return next((reading for reading in readings if not reading[:1].isupper()), readings[0])


def main() -> None:
    readings, simplified_of = cedict()
    common = {
        character: reading
        for character, reading in unihan().items()
        if reading in readings.get(character, [])
    }
    for headword, reading in COMMON.items():
        simplified = simplified_of[headword]
        forms = {headword} if simplified in simplified_of else {headword, simplified}
        for form in forms:
            if reading not in readings[form]:
                raise SystemExit(f"CC-CEDICT does not read {form} as {reading}")
            common[form] = reading

    rows = sorted((word, read) for word, read in common.items() if read != first(readings[word]))
    header = (
        "# How a headword is commonly read, where CC-CEDICT lists another reading\n"
        f"# first: Unihan {UNICODE_VERSION}'s {FIELD} (Unicode License v3), and readings\n"
        "# chosen by hand. Written by scripts/readings-table.py.\n"
    )
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    TARGET.write_text(
        header + "".join(f"{word}\t{reading}\n" for word, reading in rows), encoding="utf-8"
    )
    print(f"{len(rows)} readings -> {TARGET}")


if __name__ == "__main__":
    main()
