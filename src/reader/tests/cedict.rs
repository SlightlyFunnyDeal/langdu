//! What the real CC-CEDICT file proves that a hand-written fixture cannot:
//! that the parser survives 120,000 lines of it, that a sentence segments
//! into words the file actually holds, that the weights leave every one of
//! its headwords whole, and that every syllable of it can be put in zhuyin.
//!
//! One test, since parsing the whole of the CC-CEDICT built in is most of
//! what it costs.

use std::collections::BTreeSet;

use crate::dictionary::{CEDICT, Dictionary, EntryRef, built_in_cedict};
use crate::reader::segmenter::Segmenter;
use crate::reader::{Reader, readings, syllable_tone, zhuyin};

/// A dictionary this size is the point of the test; anything far smaller is
/// a cut-off snapshot rather than a new release.
const FEWEST_PLAUSIBLE_ENTRIES: usize = 100_000;

#[test]
fn the_built_in_file_reads_words_in_either_script_with_their_tones() {
    let cedict = built_in_cedict().expect("the snapshot un-gzips");
    let dictionary = Dictionary::from_cedict(&cedict, CEDICT).expect("the built-in file parses");
    let entries = dictionary.entry_count();
    assert!(
        entries > FEWEST_PLAUSIBLE_ENTRIES,
        "only {entries} entries parsed"
    );

    // A headword holding anything but ideographs may be cut where it always
    // was; one made of ideographs alone must stay one word.
    let segmenter = Segmenter::new(dictionary.keys());
    let cut: Vec<&str> = dictionary
        .keys()
        .filter(|key| key.chars().all(is_ideograph))
        .filter(|key| segmenter.segment(key).len() > 1)
        .collect();
    assert!(cut.is_empty(), "{} cut apart: {cut:?}", cut.len());
    every_numbered_syllable_has_its_zhuyin(&dictionary);
    let reader = Reader::gathered(0, true, [(0, dictionary)]).expect("CC-CEDICT arrived");

    words_are_read_the_common_way(&reader);

    let traditional = reader.look_up("朗讀", &[]);
    assert!(!traditional.is_empty(), "朗讀 is not in the dictionary");
    assert_eq!(traditional[0].entries[0].reading(), Some("lang3 du2"));
    let simplified = reader.look_up("朗读", &[]);
    assert_eq!(simplified[0].entries[0].headwords().next(), Some("朗讀"));

    assert_eq!(reader.reading("中文", &[]).as_deref(), Some("Zhōng wén"));
    let rendered = reader.reading("女", &[]).expect("女 has a reading");
    assert!(rendered.contains('ǚ'), "{rendered} lost its umlaut");

    // Every word the segmenter cuts is one the file answers for, whatever a
    // later snapshot adds; 今天 is too common to ever be cut apart.
    let document = reader.read("今天天氣很好，我們去公園散步。".to_owned());
    let words: Vec<&str> = document.sentences()[0]
        .words()
        .iter()
        .map(|word| &document.text()[word.clone()])
        .collect();
    assert_eq!(words[0], "今天", "{words:?}");
    for word in words.iter().filter(|word| !matches!(**word, "，" | "。")) {
        assert!(!reader.look_up(word, &[]).is_empty(), "{word} of {words:?}");
    }
}

/// What the file numbers that is not a syllable of pinyin: characters read
/// as nothing or as a bare nasal, those read as two syllables, and numbers.
const NOT_SYLLABLES: [&str; 21] = [
    "11", "21", "bai3ke4", "bai3mi3", "bai3wa3", "fen1ke4", "fen1wa3", "hao2ke4", "hao2wa3", "hm5",
    "hng5", "li2ke4", "li3wa3", "m1", "m2", "m4", "qian1ke4", "qian1wa3", "shi2ke4", "shi2wa3",
    "xx5",
];

fn every_numbered_syllable_has_its_zhuyin(dictionary: &Dictionary) {
    let without: BTreeSet<&str> = dictionary
        .entries()
        .filter_map(EntryRef::reading)
        .flat_map(|reading| reading.split(' '))
        .filter(|syllable| syllable_tone(syllable).is_some() && zhuyin(syllable).is_none())
        .collect();
    assert!(without.iter().eq(&NOT_SYLLABLES), "{without:?}");
}

/// The table of common readings was written from this snapshot: each row is
/// a reading the file lists for its headword, and not the one it lists
/// first. A word is read as its row says, in either script.
fn words_are_read_the_common_way(reader: &Reader) {
    for &(word, common) in readings::table() {
        let entries = reader.cedict().look_up(word).into_iter();
        let listed: Vec<&str> = entries.filter_map(EntryRef::reading).collect();
        assert!(listed.contains(&common), "{word} {common} of {listed:?}");
        assert_ne!(listed[0], common, "{word} needs no row");
    }
    let alone = [
        ("上", "shang4"),
        ("說", "shuo1"),
        ("那", "na4"),
        ("著", "zhe5"),
        ("得", "de5"),
        ("隻", "zhi1"),
        // Unihan has wei4, "for"; alone it is mostly "to be".
        ("為", "wei2"),
        ("了", "le5"),
    ];
    for (character, common) in alone {
        assert_eq!(reader.syllables(character), [Some(common)], "{character}");
        assert_eq!(reader.pinyin(character), Some(common), "{character}");
    }
    let words = [
        ("東西", "dong1 xi5"),
        ("东西", "dong1 xi5"),
        ("便宜", "pian2 yi5"),
        // Listed first as the book, 《大學》.
        ("大學", "da4 xue2"),
        ("北京", "Bei3 jing1"),
    ];
    for (word, common) in words {
        assert_eq!(reader.pinyin(word), Some(common), "{word}");
    }
}

/// jieba-rs's `is_cjk`, which it keeps private: a CJK Unified Ideograph,
/// extensions included. `scripts/weight-table.py` raises the same headwords.
const fn is_ideograph(character: char) -> bool {
    matches!(character,
        '\u{4E00}'..='\u{9FFF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{2A6DF}'
        | '\u{2A700}'..='\u{2B73F}'
        | '\u{2B740}'..='\u{2B81F}'
        | '\u{2B820}'..='\u{2CEAF}'
        | '\u{2CEB0}'..='\u{2EBEF}'
        | '\u{2F800}'..='\u{2FA1F}'
    )
}
