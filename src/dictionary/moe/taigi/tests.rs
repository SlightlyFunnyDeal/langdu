//! 《臺灣台語常用詞辭典》 read from a small workbook, its sheets named,
//! headed and ordered as the ministry's are.

use super::*;
use crate::dictionary::moe::ods::tests::{drawn, imported, lines, workbook};
use crate::dictionary::{Dictionary, Named};

type Sheet = (&'static str, Vec<Vec<&'static str>>);

/// The sheet of words, out of the order of its ids as the ministry's is:
/// a word written with a borrowed character, 一 read two ways, a word both
/// languages share, which has no sense, and a main word nothing is said of.
fn words() -> Sheet {
    let rows = vec![
        vec![
            "詞目id",
            "詞目類型",
            "漢字",
            "羅馬字",
            "分類",
            "羅馬字音檔檔名",
        ],
        vec!["3", "單字不成詞者", "乜【替】", "mí", "", ""],
        vec!["1", "主詞目", "一", "tsi̍t", "", "1(1)"],
        vec!["0", "主詞目", "一", "it", "", ""],
        vec!["4", "臺華共同詞", "人品", "jîn-phín/lîn-phín", "", ""],
        vec!["5", "主詞目", "空", "", "", ""],
    ];
    ("詞目", rows)
}

/// The sheets of what a word is made of, in the file's order, the last of
/// them one no entry is drawn from.
fn parts() -> Vec<Sheet> {
    let senses = vec![
        vec!["詞目id", "義項id", "詞性", "解說"],
        vec!["1", "1", "數詞", "數目。"],
        vec!["1", "2", "形容詞", "全部的、整個的。"],
        vec!["3", "7", "", "什麼。"],
        vec!["0", "8", "數詞", "第一。"],
    ];
    let examples = vec![
        vec![
            "詞目id",
            "義項id",
            "例句順序",
            "漢字",
            "羅馬字",
            "華語",
            "音檔檔名",
        ],
        vec!["1", "1", "1", "一蕊花", "tsi̍t luí hue", "一朵花", "1-1-1"],
    ];
    let spoken = vec![vec!["詞目id", "漢字", "羅馬字"], vec!["1", "一", "it"]];
    let places = vec![
        vec!["詞目id", "漢字", "鹿港偏泉腔"],
        vec!["1", "一", "tsi̍t"],
    ];
    vec![
        ("義項", senses),
        ("例句", examples),
        ("又唸作", spoken),
        ("語音差異", places),
    ]
}

/// The sheets after those: a word's other characters, and the words near
/// and opposite a sense or a word, one of them said twice.
fn related() -> Vec<Sheet> {
    let variants = vec![vec!["詞目id", "漢字", "異用字"], vec!["1", "一", "蜀 "]];
    let near = vec![
        vec![
            "義項id",
            "詞目漢字",
            "解說",
            "對應義項id",
            "對應詞目漢字",
            "對應解說",
        ],
        vec!["2", "一", "全部的、整個的。", "2840", "全", "所有、整個。"],
        vec!["2", "一", "全部的、整個的。", "2841", "全", "完備。"],
        vec!["2", "一", "全部的、整個的。", "10878", "規", "整個。"],
    ];
    let opposite = vec![
        vec!["義項id", "詞目漢字", "解說", "對應詞目id", "對應詞目漢字"],
        vec!["2", "一", "全部的、整個的。", "9", "半"],
    ];
    let of_word = vec![
        vec!["詞目id", "詞目漢字", "對應詞目id", "對應詞目漢字"],
        vec!["1", "一", "8", "單"],
    ];
    vec![
        ("異用字", variants),
        ("義項tuì義項近義", near),
        ("義項tuì詞目反義", opposite),
        ("詞目tuì詞目近義", of_word),
    ]
}

fn sheets() -> Vec<Sheet> {
    let mut sheets = vec![words()];
    sheets.extend(parts());
    sheets.extend(related());
    sheets
}

#[test]
fn a_word_is_an_entry_drawn_from_every_sheet_that_names_it() {
    let read = imported("kautian.ods", &workbook(&sheets()));
    let dictionary = read.dictionary;
    assert_eq!(dictionary.name(), "臺灣台語常用詞辭典");
    assert!(dictionary.is_as_written());
    // Read two ways, the word's entries come in the sheet's order.
    let readings: Vec<_> = dictionary
        .look_up("一")
        .iter()
        .map(|entry| entry.reading())
        .collect();
    assert_eq!(readings, [Some("tsi̍t"), Some("it")]);
    let one = [
        (0, "又唸作 it"),
        (0, "數詞 數目。"),
        (1, "一蕊花"),
        (2, "tsi̍t luí hue"),
        (2, "一朵花"),
        (0, "形容詞 全部的、整個的。"),
        (1, "近義 全、規"),
        (1, "反義 半"),
        (0, "近義 單"),
        (0, "異用字 蜀"),
    ];
    assert_eq!(drawn(&dictionary, "一", 0), lines(&one));
    // A main word nothing is said of has no text, and is left out.
    assert_eq!((dictionary.entry_count(), read.skipped), (4, 1));
}

/// A text written with a word's other character finds it, a borrowed
/// character's mark is shown and not looked up by, and a word with no
/// sense is in the dictionary under its kind, read as the ministry writes.
#[test]
fn a_word_is_found_by_its_characters_and_shown_as_published() {
    let dictionary = imported("kautian.ods", &workbook(&sheets())).dictionary;
    assert_eq!(dictionary.look_up("蜀")[0].reading(), Some("tsi̍t"));
    assert_eq!(dictionary.look_up("乜【替】"), []);
    let what = [(0, "【替】"), (0, "單字不成詞者"), (0, "什麼。")];
    assert_eq!(drawn(&dictionary, "乜", 0), lines(&what));
    let shared = dictionary.look_up("人品");
    assert_eq!(shared[0].reading(), Some("jîn-phín/lîn-phín"));
    assert_eq!(drawn(&dictionary, "人品", 0), lines(&[(0, "臺華共同詞")]));
}

/// The file is written again each night, so its credit states no release.
#[test]
fn it_is_credited_to_the_ministry_with_no_release() {
    let dictionary = imported("kautian.ods", &workbook(&sheets())).dictionary;
    assert_eq!(
        Dictionary::summary_in(&mut std::io::Cursor::new(dictionary.compiled()))
            .expect("a compiled head")
            .credit,
        Some(
            "中華民國教育部（Ministry of Education, R.O.C.）。《臺灣台語常用詞辭典》\
             網址：https://sutian.moe.edu.tw/"
                .to_owned()
        )
    );
}

#[test]
fn a_sheet_that_lacks_a_column_is_refused_by_name() {
    let mut sheets = vec![words()];
    sheets.push((
        "義項",
        vec![vec!["詞目id", "義項id", "詞性"], vec!["1", "1", "數詞"]],
    ));
    let bytes = workbook(&sheets);
    let file = Named {
        name: "kautian.ods",
        bytes: &bytes,
    };
    let error = Dictionary::import(&[file], None).expect_err("a sense has no text");
    let Error::Unsupported(reason) = error else {
        panic!("not refused as unsupported: {error}");
    };
    assert!(
        reason.contains("kautian.ods") && reason.contains("解說") && reason.contains("義項"),
        "{reason}"
    );
}
