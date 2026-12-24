//! The front end over lexicons written out by hand, and against the
//! front end the voice was trained behind.
//!
//! `tests/fixtures/primetts-spelled.tsv` holds sentences with g2pW's
//! reading of each character and the symbols upstream makes of them. It was
//! recorded from `scripts/frontend_bopomofo.py` and `scripts/text_norm.py` at
//! commit `7c47a46121d7006b2fc3cf7c49349fe5a86a9c5d` of
//! <https://huggingface.co/Luigi/PrimeTTS>. The sentences keep to what both
//! front ends treat alike: no digits, no marks but ，。？！, and English words
//! the pronouncing dictionary first gives as `g2p_en` says them.

use std::fmt::Write;

use super::symbols::{CHINESE, ENGLISH};
use super::*;
use crate::tts::text::rewriting;

const SPELLED: &str = include_str!("../../../../tests/fixtures/primetts-spelled.tsv");

/// The voice's symbols in the order of their rows: what stands for no
/// sound, zhuyin, `ARPAbet`, the marks, and the vowel of an empty rime.
const SPECIAL: [&str; 4] = ["_blank", "_pad", "UNK", "SP"];
const ZHUYIN: std::ops::RangeInclusive<char> = 'ㄅ'..='ㄩ';
const ARPABET: [&str; 39] = [
    "AA", "AE", "AH", "AO", "AW", "AY", "B", "CH", "D", "DH", "EH", "ER", "EY", "F", "G", "HH",
    "IH", "IY", "JH", "K", "L", "M", "N", "NG", "OW", "OY", "P", "R", "S", "SH", "T", "TH", "UH",
    "UW", "V", "W", "Y", "Z", "ZH",
];
const MARKS: [&str; 7] = [",", ".", "?", "!", "…", "-", "'"];
const SYLLABIC: &str = "ㄭ";

const DICTIONARY: &str = "coffee K AA1 F IY0\nhello HH AH0 L OW1\nhello(2) HH EH0 L OW1\n";

const LEXICON: &str = r#"{
    "characters": {
        "和": "ㄏㄢ4", "麵": "ㄇㄧㄢ4", "包": "ㄅㄠ1", "好": "ㄏㄠ3", "一": "ㄧ1", "不": "ㄅㄨ4",
        "看": "ㄎㄢ4", "天": "ㄊㄧㄢ1", "第": "ㄉㄧ4", "十": "ㄕ2", "五": "ㄨ3", "二": "ㄦ4",
        "百": "ㄅㄞ3", "分": "ㄈㄣ1", "之": "ㄓ1"
    },
    "phrases": {
        "和麵": ["ㄏㄨㄛ4", "ㄇㄧㄢ4"], "麵包": ["ㄇㄧㄢ4", "ㄅㄠ5"], "一好": ["ㄧ1", "ㄏㄠ3"],
        "好一天": ["ㄏㄠ3", "ㄧ1", "ㄊㄧㄢ1"], "一看": ["ㄧ4", "ㄎㄢ4"],
        "好不": ["ㄏㄠ3", "ㄅㄨ2"], "不好看": ["ㄅㄨ4", "ㄏㄠ3", "ㄎㄢ4"],
        "之五": ["ㄓ1", "ㄨ1"]
    }
}"#;

fn symbol_names() -> Vec<String> {
    let zhuyin: Vec<String> = ZHUYIN.map(String::from).collect();
    SPECIAL
        .iter()
        .map(|name| (*name).to_owned())
        .chain(zhuyin)
        .chain(ARPABET.iter().chain(&MARKS).map(|name| (*name).to_owned()))
        .chain([SYLLABIC.to_owned()])
        .collect()
}

fn text(lexicon: &str, rules: &[Vec<u8>]) -> Text {
    let table = serde_json::json!({ "symbols": symbol_names() }).to_string();
    let rules: Vec<&[u8]> = rules.iter().map(Vec::as_slice).collect();
    Text {
        symbols: Symbols::read(table.as_bytes()).expect("a symbol table"),
        lexicon: Lexicon::read(lexicon.as_bytes()).expect("a lexicon"),
        english: English::read(DICTIONARY.as_bytes()).expect("a dictionary"),
        rules: Rules::read(&rules).expect("rules"),
    }
}

/// Where a symbol may stand in a syllable: an initial, a medial, or a
/// final, in that order and at most one of each. Nothing for what is not
/// zhuyin.
fn place(name: &str) -> Option<usize> {
    let symbol = name.chars().next().filter(|_| name.chars().count() == 1)?;
    match symbol {
        'ㄅ'..='ㄙ' => Some(0),
        'ㄧ'..='ㄩ' => Some(1),
        'ㄚ'..='ㄦ' | 'ㄭ' => Some(2),
        _ => None,
    }
}

/// A spelling as it would be written: each syllable's symbols run
/// together before its tone, a space between one tone and the next.
fn written(spelling: &Spelling) -> String {
    let names = symbol_names();
    let mut written = String::new();
    for (at, (id, tone)) in spelling.ids.iter().zip(&spelling.tones).enumerate() {
        let name = &names[*id as usize];
        let next = spelling
            .ids
            .get(at + 1)
            .map(|next| names[*next as usize].as_str());
        let is_within_a_syllable = spelling.tones.get(at + 1) == Some(tone)
            && place(name).is_some()
            && place(name) < next.and_then(place);
        written.push_str(name);
        if !is_within_a_syllable {
            write!(written, "{tone} ").expect("a string");
        }
    }
    written.trim_end().to_owned()
}

fn said(words: &[&str]) -> String {
    written(&text(LEXICON, &[]).spell(words))
}

#[test]
fn a_phrase_is_read_only_where_it_ends_with_a_word() {
    assert_eq!(said(&["和", "麵包"]), "ㄏㄢ4 ㄇㄧㄢ4 ㄅㄠ5");
    assert_eq!(said(&["和麵", "包"]), "ㄏㄨㄛ4 ㄇㄧㄢ4 ㄅㄠ1");
}

#[test]
fn a_word_the_lexicon_lacks_is_read_by_the_phrases_in_it() {
    assert_eq!(said(&["麵包天", "好"]), "ㄇㄧㄢ4 ㄅㄠ5 ㄊㄧㄢ1 ㄏㄠ3");
    assert_eq!(said(&["天和麵", "包"]), "ㄊㄧㄢ1 ㄏㄨㄛ4 ㄇㄧㄢ4 ㄅㄠ1");
    assert_eq!(said(&["天和", "麵好"]), "ㄊㄧㄢ1 ㄏㄢ4 ㄇㄧㄢ4 ㄏㄠ3");
}

#[test]
fn a_phrase_the_words_cut_in_two_is_still_read_whole() {
    assert_eq!(said(&["麵", "包"]), "ㄇㄧㄢ4 ㄅㄠ5");
}

/// 一 and 不 take their tone from what follows them, unless the dictionary
/// settled it within a phrase or 一 is counted.
#[test]
fn one_and_not_change_tone_where_they_should_and_nowhere_else() {
    let rows: [(&[&str], &str); 14] = [
        // From what follows.
        (&["一", "麵"], "ㄧ2 ㄇㄧㄢ4"),
        (&["一", "天"], "ㄧ4 ㄊㄧㄢ1"),
        (&["不", "看"], "ㄅㄨ2 ㄎㄢ4"),
        (&["不", "好"], "ㄅㄨ4 ㄏㄠ3"),
        (&["看", "一", "。"], "ㄎㄢ4 ㄧ1 .0"),
        // A 不 ending a phrase is settled, and no other in one.
        (&["好不", "好"], "ㄏㄠ3 ㄅㄨ4 ㄏㄠ3"),
        (&["好不", "看"], "ㄏㄠ3 ㄅㄨ2 ㄎㄢ4"),
        (&["不好看", "看"], "ㄅㄨ4 ㄏㄠ3 ㄎㄢ4 ㄎㄢ4"),
        // A counted 一 keeps its own tone.
        (&["第", "一", "天"], "ㄉㄧ4 ㄧ1 ㄊㄧㄢ1"),
        (&["十", "一", "天"], "ㄕㄭ2 ㄧ1 ㄊㄧㄢ1"),
        (&["一", "五", "天"], "ㄧ1 ㄨ3 ㄊㄧㄢ1"),
        // A 一 opening a phrase in its own tone is settled, and no other in one.
        (&["一好"], "ㄧ4 ㄏㄠ3"),
        (&["一看"], "ㄧ4 ㄎㄢ4"),
        (&["好一天"], "ㄏㄠ3 ㄧ1 ㄊㄧㄢ1"),
    ];
    for (words, expected) in rows {
        assert_eq!(said(words), expected, "{words:?}");
    }
}

#[test]
fn english_is_said_in_its_own_language_with_a_pause_after_each_word() {
    let spelling = text(LEXICON, &[]).spell(&["好", " ", "Hello", " ", "ok", "好"]);

    assert_eq!(written(&spelling), "ㄏㄠ3 SP0 HH0 AH0 L0 OW1 SP0 ㄏㄠ3");
    assert_eq!(
        spelling.languages,
        [
            CHINESE, CHINESE, CHINESE, ENGLISH, ENGLISH, ENGLISH, ENGLISH, ENGLISH, CHINESE,
            CHINESE
        ]
    );
    assert_eq!(spelling.unread, "ok");
    for quoted in [
        ["\"", "Hello", "\""],
        ["'", "Hello", "'"],
        ["\u{2018}", "Hello", "\u{2019}"],
    ] {
        assert_eq!(said(&quoted), said(&["Hello"]));
    }
}

#[test]
fn punctuation_is_the_marks_the_voice_pauses_at_and_a_bracket_a_comma() {
    assert_eq!(
        said(&["「", "好", "」", "，", "好", "（", "好", "）", "。"]),
        "ㄏㄠ3 ,0 ㄏㄠ3 ,0 ㄏㄠ3 ,0 .0"
    );
    assert_eq!(
        said(&[" ", "好", "…", "'", "好", "？"]),
        "ㄏㄠ3 …0 ㄏㄠ3 ?0"
    );
}

/// 之五 is a phrase of the fixture's, which the 之 of a per cent sign is
/// not read into: the sign is said apart from its number.
#[test]
fn a_per_cent_sign_is_read_before_its_number_and_for_its_number() {
    let spelling = text(LEXICON, &[]).spell(&["好", "五", "十", "%"]);

    assert_eq!(written(&spelling), "ㄏㄠ3 ㄅㄞ3 ㄈㄣ1 ㄓㄭ1 ㄨ3 ㄕㄭ2");
    assert_eq!(spelling.ends, [2, 9, 11, 11]);
    assert_eq!(said(&["好", "%"]), "ㄏㄠ3");
}

#[test]
fn what_a_rule_writes_for_a_word_is_said_for_that_word() {
    let rule = rewriting(b'2', "十二".as_bytes());
    let spelling = text(LEXICON, &[rule]).spell(&["第", "2", "天", "。"]);

    assert_eq!(written(&spelling), "ㄉㄧ4 ㄕㄭ2 ㄦ4 ㄊㄧㄢ1 .0");
    assert_eq!(spelling.ends, [2, 5, 8, 9]);
}

#[test]
fn what_nothing_is_said_for_is_told_and_a_sentence_of_it_is_not_voiced() {
    let text = text(LEXICON, &[]);

    let spelling = text.spell(&["好", "嗨", "ж", "/"]);

    assert_eq!(spelling.unread, "嗨ж");
    assert!(spelling.is_voiced);
    assert!(!text.spell(&["嗨", "。", " "]).is_voiced);
    assert_eq!(text.spell(&[]), Spelling::default());
}

/// A sentence in runs of characters that have a reading, each a word and
/// a lexicon entry of its own, so that the readings it is spelled from are
/// the recorded ones.
fn recorded_lexicon<'a>(sentence: &'a str, readings: &str) -> (Vec<&'a str>, String) {
    let mut words: Vec<&str> = Vec::new();
    let mut phrases = serde_json::Map::new();
    let mut characters = serde_json::Map::new();
    let mut run: Option<(usize, Vec<&str>)> = None;
    let ends = sentence
        .char_indices()
        .map(|(at, _)| at)
        .skip(1)
        .chain([sentence.len()]);
    for (((at, character), end), reading) in
        sentence.char_indices().zip(ends).zip(readings.split(' '))
    {
        let is_read = reading != "-";
        if !is_read && let Some((from, held)) = run.take() {
            words.push(&sentence[from..at]);
            phrases.insert(sentence[from..at].to_owned(), held.into());
        }
        if is_read {
            characters.insert(character.to_string(), reading.into());
            run.get_or_insert((at, Vec::new())).1.push(reading);
        } else {
            words.push(&sentence[at..end]);
        }
    }
    if let Some((from, held)) = run {
        words.push(&sentence[from..]);
        phrases.insert(sentence[from..].to_owned(), held.into());
    }
    let lexicon = serde_json::json!({ "characters": characters, "phrases": phrases });
    (words, lexicon.to_string())
}

#[test]
fn recorded_readings_are_spelled_as_the_voice_was_trained_on() {
    let rows = |column: &str| -> Vec<u32> {
        column
            .split(' ')
            .map(|row| row.parse().expect("a row"))
            .collect()
    };
    for line in SPELLED.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        let (words, lexicon) = recorded_lexicon(columns[0], columns[1]);

        let spelling = text(&lexicon, &[]).spell(&words);

        assert_eq!(spelling.ids, rows(columns[2]), "{}", columns[0]);
        assert_eq!(spelling.tones, rows(columns[3]), "{}", columns[0]);
        assert_eq!(spelling.languages, rows(columns[4]), "{}", columns[0]);
    }
}
