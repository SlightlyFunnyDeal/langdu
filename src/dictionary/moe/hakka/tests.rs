//! 《臺灣客語辭典》 read from small sheets, their rows shaped as the
//! ministry's are.

use super::*;
use crate::dictionary::moe::ods::tests::{drawn, imported, lines, workbook};
use crate::dictionary::{Dictionary, Error, Named};

const HEADER: [&str; 11] = [
    "序號",
    "詞目",
    "詞性",
    "詞目索引",
    "音讀",
    "方言點",
    "釋義",
    "例句",
    "相似詞",
    "相反詞",
    "對應音檔名稱",
];

/// 食 as the 饒平 file has it, with two of its senses.
const EAT: [&str; 11] = [
    "13380",
    "食",
    "動\u{3000}名",
    " ",
    "shed5\u{3000}又讀shid5",
    "卓蘭|sed5\u{3000}平鎮|siid5",
    "1.吃。口中咀嚼食物後嚥下。\u{3000}2.謀生。\u{3000}",
    "例：食飯（吃飯）、食茶(（喝茶）)\n例：食頭路(（就業維生）)\n",
    "囫咈",
    " ",
    "\u{3000}hk0000011692-1-4",
];

/// A word with more senses than lines of examples, one with a reading and
/// nothing else, and one whose headword ends in the space the file leaves.
const ROOM: [&str; 11] = [
    "3650",
    "間房\u{3000}",
    " ",
    " ",
    "gien11 fong55\u{3000}",
    "",
    "1.房間。\u{3000}2.房屋內的隔間。",
    "例：總共有七隻間房。(一共有七個房間。)",
    " ",
    " ",
    "\u{3000}",
];
const LIKE: [&str; 11] = [
    "12812",
    "就像",
    " ",
    " ",
    "ciu24 ciong53\u{3000}",
    "",
    "",
    "",
    " ",
    " ",
    "\u{3000}",
];

fn sheet(rows: &[[&'static str; 11]]) -> Vec<u8> {
    let mut all = vec![HEADER.to_vec()];
    all.extend(rows.iter().map(|row| row.to_vec()));
    workbook(&[("Exported data", all)])
}

#[test]
fn an_entry_is_laid_out_with_its_text_as_published() {
    let dictionary = imported("饒平腔詞條詞目文字.ods", &sheet(&[EAT])).dictionary;
    assert_eq!(dictionary.name(), "臺灣客語辭典（饒平腔）");
    assert!(dictionary.is_as_written());
    assert_eq!(dictionary.look_up("食")[0].reading(), Some("shed5"));
    let expected = [
        (0, "又讀shid5"),
        (0, "方言點 卓蘭|sed5\u{3000}平鎮|siid5"),
        (0, "動\u{3000}名"),
        (0, "1.吃。口中咀嚼食物後嚥下。"),
        (1, "例：食飯（吃飯）、食茶(（喝茶）)"),
        (0, "2.謀生。"),
        (1, "例：食頭路(（就業維生）)"),
        (0, "相似詞"),
        (1, "囫咈"),
    ];
    assert_eq!(drawn(&dictionary, "食", 0), lines(&expected));
}

/// Examples that do not come a line a sense follow the senses, a row with
/// a reading and no text is counted and left out, and a headword loses the
/// space after it.
#[test]
fn examples_no_sense_claims_follow_and_a_row_of_no_text_is_skipped() {
    let imported = imported("四縣腔詞條詞目文字.ods", &sheet(&[ROOM, LIKE]));
    assert_eq!(imported.skipped, 1);
    let dictionary = imported.dictionary;
    assert_eq!(dictionary.look_up("就像"), []);
    assert_eq!(
        dictionary.look_up("間房")[0].reading(),
        Some("gien11 fong55")
    );
    let expected = [
        (0, "1.房間。"),
        (0, "2.房屋內的隔間。"),
        (0, "例：總共有七隻間房。(一共有七個房間。)"),
    ];
    assert_eq!(drawn(&dictionary, "間房", 0), lines(&expected));
}

/// 南四縣腔 ends in 四縣腔, and is not taken for it.
#[test]
fn the_dialect_is_told_by_the_files_name() {
    assert_eq!(name("南四縣腔詞條詞目文字.ods"), "臺灣客語辭典（南四縣腔）");
    assert_eq!(
        name("dir/四縣腔詞條詞目文字 (1).ods"),
        "臺灣客語辭典（四縣腔）"
    );
    assert_eq!(name("sixian.ods"), "臺灣客語辭典");
}

#[test]
fn it_is_credited_to_the_ministry_with_the_day_its_sheets_were_written() {
    let dictionary = imported("sixian.ods", &sheet(&[EAT])).dictionary;
    assert_eq!(
        Dictionary::summary_in(&mut std::io::Cursor::new(dictionary.compiled()))
            .expect("a compiled head")
            .credit,
        Some(
            "中華民國教育部（Ministry of Education, R.O.C.）。《臺灣客語辭典》\
             （版本編號：20261020）網址：https://hakkadict.moe.edu.tw/"
                .to_owned()
        )
    );
}

/// Only the first sheet is the dictionary's, and a sheet that is no
/// dictionary of the ministry's is refused, naming those that are read.
#[test]
fn a_second_sheet_is_passed_over_and_an_unknown_one_refused() {
    let header = HEADER.to_vec();
    let bytes = workbook(&[
        ("Exported data", vec![header.clone(), EAT.to_vec()]),
        ("notes", vec![header, ROOM.to_vec()]),
    ]);
    let dictionary = imported("sixian.ods", &bytes).dictionary;
    assert_eq!(dictionary.entry_count(), 1);

    let unknown = workbook(&[("s", vec![vec!["單字", "注音"], vec!["漂", "ㄆㄧㄠ"]])]);
    let file = Named {
        name: "mini.ods",
        bytes: &unknown,
    };
    let error = Dictionary::import(&[file], None).expect_err("no dictionary this reads");
    let Error::Unsupported(reason) = error else {
        panic!("not refused as unsupported: {error}");
    };
    assert!(
        reason.contains("mini.ods") && reason.contains(NAME),
        "{reason}"
    );
}
