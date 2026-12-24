//! Reading the ministry's sheets, from small workbooks written here in the
//! shape the ministry's own are.

mod workbook;

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use super::*;
use crate::dictionary::{Dictionary, RunKind};

/// The 簡編本's headers, as its 2026-09-29 release has them.
const CONCISED_HEADER: [&str; 15] = [
    "字詞名",
    "字詞號",
    "部首字",
    "總筆畫數",
    "部首外筆畫數",
    "多音排序",
    "注音一式",
    "變體類型 1:變 2:又音 3:語音 4:讀音",
    "變體注音",
    "漢語拼音",
    "變體漢語拼音",
    "相似詞",
    "相反詞",
    "釋義",
    "多音參見訊息",
];

/// The 成語典's headers.
const IDIOMS_HEADER: [&str; 22] = [
    "編號",
    "成語",
    "注音",
    "漢語拼音",
    "釋義",
    "典源文獻名稱",
    "典源文獻內容",
    "典源注解",
    "典源參考資料",
    "典故說明",
    "書證",
    "用法說明-語義說明",
    "用法說明-使用類別",
    "用法說明-例句",
    "辨識-形音辨誤",
    "辨識-同",
    "辨識-異",
    "辨識-例句",
    "近義成語",
    "反義成語",
    "參考詞語",
    "主條成語／非主條成語",
];

/// A workbook of `rows`, each cell a shared string as the ministry writes
/// them, and an empty cell left out as Excel leaves it.
fn workbook(rows: &[Vec<&str>]) -> Vec<u8> {
    let mut strings: Vec<&str> = Vec::new();
    let mut sheet = String::from("<worksheet><sheetData>");
    for (number, row) in rows.iter().enumerate() {
        write!(sheet, "<row r=\"{}\">", number + 1).expect("a string takes it");
        for (column, text) in row.iter().enumerate().filter(|(_, text)| !text.is_empty()) {
            let index = strings
                .iter()
                .position(|held| held == text)
                .unwrap_or_else(|| {
                    strings.push(text);
                    strings.len() - 1
                });
            let letter = char::from(b'A' + u8::try_from(column).expect("a few columns"));
            write!(
                sheet,
                "<c r=\"{letter}{}\" t=\"s\"><v>{index}</v></c>",
                number + 1
            )
            .expect("a string takes it");
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let shared = strings.iter().fold(String::new(), |mut shared, text| {
        write!(
            shared,
            "<si><t xml:space=\"preserve\">{}</t></si>",
            escaped(text)
        )
        .expect("a string takes it");
        shared
    });
    zipped(&[
        (
            "xl/sharedStrings.xml",
            format!("<sst>{shared}</sst>").as_bytes(),
        ),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])
}

/// `text` as XML holds it, with a carriage return as the xlsx escape.
fn escaped(text: &str) -> String {
    quick_xml::escape::escape(text).replace('\r', "_x000D_")
}

pub(super) fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("a file starts");
        zip.write_all(bytes).expect("it is written");
    }
    zip.finish().expect("the zip closes").into_inner()
}

/// A row of a sheet headed `header`, with `cells` set by the header each
/// starts, the rest empty.
fn row(header: &[&str], cells: &[(&str, &'static str)]) -> Vec<&'static str> {
    let mut row = vec![""; header.len()];
    for (name, text) in cells {
        let at = header
            .iter()
            .position(|held| held.starts_with(name))
            .expect("a header");
        row[at] = text;
    }
    row
}

fn imported(name: &str, bytes: &[u8]) -> Dictionary {
    ods::tests::imported(name, bytes).dictionary
}

/// Each line of `word`'s first entry, with its indent.
fn drawn(dictionary: &Dictionary, word: &str) -> Vec<(u8, String)> {
    ods::tests::drawn(dictionary, word, 0)
}

fn rows_of(header: &[&'static str], rows: Vec<Vec<&'static str>>) -> Vec<Vec<&'static str>> {
    let mut all = vec![header.to_vec()];
    all.extend(rows);
    all
}

const BALE: [(&str, &str); 7] = [
    ("字詞名", "罷了"),
    ("注音一式", "ㄅㄚˋ\u{3000}˙ㄌㄜ\u{3000}"),
    ("變體類型", "又音 "),
    ("變體注音", "ㄅㄚˋ\u{3000}ㄌㄧㄠˇ"),
    ("漢語拼音", "bà le"),
    ("變體漢語拼音", "bà liǎo"),
    (
        "釋義",
        "1.僅此而已。[例]只不過是停電罷了，不要緊張！\r\n\
         2.算了。表示失望、放棄不想再勉強的語氣。[例]罷了！罷了！再怎麼努力都是白費。",
    ),
];

/// A 簡編本 workbook of one word read `reading`, for tests elsewhere that
/// need a dictionary the ministry credits: its file name dates its release.
pub(crate) fn concised_workbook(word: &'static str, reading: &'static str) -> Vec<u8> {
    let entry = row(
        &CONCISED_HEADER,
        &[("字詞名", word), ("漢語拼音", reading), ("釋義", "數目。")],
    );
    workbook(&rows_of(&CONCISED_HEADER, vec![entry]))
}

#[test]
fn a_concised_entry_is_laid_out_with_its_markers_kept() {
    let mut cells = BALE.to_vec();
    cells.push(("相似詞", "[似]1.而已"));
    cells.push(("相反詞", "[反]堅持"));
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(&CONCISED_HEADER, &cells)],
    ));
    let dictionary = imported("dict_concised_2014_20260929.xlsx", &bytes);
    assert_eq!(dictionary.name(), CONCISED);
    let entry = dictionary.look_up("罷了")[0];
    assert_eq!(entry.reading(), Some("bà le"));
    assert_eq!(
        drawn(&dictionary, "罷了"),
        [
            (0, "ㄅㄚˋ\u{3000}˙ㄌㄜ".to_owned()),
            (0, "又音 ㄅㄚˋ\u{3000}ㄌㄧㄠˇ  bà liǎo".to_owned()),
            (0, "1.僅此而已。".to_owned()),
            (1, "[例]只不過是停電罷了，不要緊張！".to_owned()),
            (0, "2.算了。表示失望、放棄不想再勉強的語氣。".to_owned()),
            (1, "[例]罷了！罷了！再怎麼努力都是白費。".to_owned()),
            (0, "[似]1.而已".to_owned()),
            (0, "[反]堅持".to_owned()),
        ]
    );
}

#[test]
fn a_bare_line_break_parts_senses_too() {
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(
            &CONCISED_HEADER,
            &[
                ("字詞名", "八"),
                ("漢語拼音", "bā"),
                ("釋義", "1.數目。\n2.姓。"),
            ],
        )],
    ));
    let lines = drawn(&imported("c.xlsx", &bytes), "八");
    assert_eq!(
        lines,
        [(0, "1.數目。".to_owned()), (0, "2.姓。".to_owned())]
    );
}

#[test]
fn a_dictionary_is_credited_as_its_notes_ask_with_its_release() {
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(&CONCISED_HEADER, &BALE)],
    ));
    let dictionary = imported("dict_concised_2014_20260929.zip", &bytes);
    assert_eq!(
        Dictionary::summary_in(&mut std::io::Cursor::new(dictionary.compiled()))
            .expect("a compiled head")
            .credit,
        Some(
            "中華民國教育部（Ministry of Education, R.O.C.）。《國語辭典簡編本》\
             （版本編號：20260929）網址：http://dict.concised.moe.edu.tw/"
                .to_owned()
        )
    );
    let undated = imported("concised.xlsx", &bytes);
    let credit = Dictionary::summary_in(&mut std::io::Cursor::new(undated.compiled()))
        .expect("a compiled head")
        .credit;
    assert!(credit.is_some_and(|credit| !credit.contains("版本編號")));
}

#[test]
fn an_example_is_set_apart_from_its_sense() {
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(&CONCISED_HEADER, &BALE)],
    ));
    let dictionary = imported("c.xlsx", &bytes);
    let kinds: Vec<Vec<RunKind>> = dictionary.look_up("罷了")[0]
        .lines()
        .map(|line| line.runs.iter().map(|run| run.kind).collect())
        .collect();
    assert_eq!(kinds[3], [RunKind::Label, RunKind::Example]);
    assert_eq!(kinds[1][0], RunKind::Label, "the variant's kind is a label");
}

#[test]
fn the_xlsx_escape_for_a_carriage_return_is_a_line_break() {
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(
            &CONCISED_HEADER,
            &[
                ("字詞名", "八"),
                ("漢語拼音", "bā"),
                (
                    "釋義",
                    "1.介於七與九之間的自然數。_x000D_\n2.表示數量是八的。",
                ),
            ],
        )],
    ));
    let lines = drawn(&imported("c.xlsx", &bytes), "八");
    assert_eq!(
        lines,
        [
            (0, "1.介於七與九之間的自然數。".to_owned()),
            (0, "2.表示數量是八的。".to_owned())
        ]
    );
}

#[test]
fn a_polyphones_readings_come_in_the_ministrys_order_not_the_sheets() {
    let rows = vec![
        row(
            &CONCISED_HEADER,
            &[
                ("字詞名", "行"),
                ("多音排序", "3"),
                ("漢語拼音", "háng"),
                ("釋義", "行列。"),
            ],
        ),
        row(
            &CONCISED_HEADER,
            &[("字詞名", "八"), ("漢語拼音", "bā"), ("釋義", "數目。")],
        ),
        row(
            &CONCISED_HEADER,
            &[
                ("字詞名", "行"),
                ("多音排序", "1"),
                ("漢語拼音", "xíng"),
                ("釋義", "走。"),
            ],
        ),
    ];
    let dictionary = imported("c.xlsx", &workbook(&rows_of(&CONCISED_HEADER, rows)));
    let readings: Vec<_> = dictionary
        .look_up("行")
        .iter()
        .map(|entry| entry.reading())
        .collect();
    assert_eq!(readings, [Some("xíng"), Some("háng")]);
}

#[test]
fn the_revised_dictionary_shows_an_original_name_and_a_variant_character() {
    let mut header = CONCISED_HEADER.to_vec();
    header.extend(["辭條別名", "異體字"]);
    let mut row = row(
        &CONCISED_HEADER,
        &[
            ("字詞名", "巴比倫"),
            ("漢語拼音", "bā bǐ lún"),
            ("釋義", "[名]\r\n古國名。"),
        ],
    );
    row.extend(["Babylon", "異體字"]);
    let dictionary = imported(
        "dict_revised_2015_20260929.xlsx",
        &workbook(&rows_of(&header, vec![row])),
    );
    assert_eq!(dictionary.name(), REVISED);
    let lines = drawn(&dictionary, "巴比倫");
    assert_eq!(lines[0], (0, "原文 Babylon".to_owned()));
    assert_eq!(lines[1], (0, "異體字".to_owned()));
    assert_eq!(
        lines[2],
        (0, "[名]".to_owned()),
        "a part of speech alone is its own line"
    );
}

/// A main idiom with its usage and a story the card leaves out, and a
/// secondary one pointing to another.
fn idioms() -> Vec<Vec<&'static str>> {
    vec![
        row(
            &IDIOMS_HEADER,
            &[
                ("成語", "一毛不拔"),
                (
                    "注音",
                    "ㄧ\u{3000}ㄇㄠˊ\u{3000}ㄅㄨˋ\u{3000}ㄅㄚˊ\u{3000}（變）\u{3000}ㄧˋ\u{3000}ㄇㄠˊ\u{3000}ㄅㄨˋ\u{3000}ㄅㄚˊ",
                ),
                ("漢語拼音", "yī máo bù bá （變） yì máo bù bá"),
                ("釋義", "比喻自私自利。"),
                ("典故說明", "楊朱的貴己學說……"),
                ("用法說明-語義說明", "形容人非常吝嗇。貶義。"),
                ("用法說明-使用類別", "用在「吝嗇愛財」的表述上。"),
                (
                    "用法說明-例句",
                    "他就像隻鐵公雞，一毛不拔。\r\n這種人真是一毛不拔的吝嗇鬼。",
                ),
                ("近義成語", "愛財如命"),
                ("主條成語／非主條成語", "主條成語"),
            ],
        ),
        row(
            &IDIOMS_HEADER,
            &[
                ("成語", "游刃有餘"),
                ("漢語拼音", "yóu rèn yǒu yú"),
                ("釋義", "即「遊刃有餘」。見「遊刃有餘」條。"),
                ("典故說明", "此處所列為「遊刃有餘」之典故說明。"),
                ("主條成語／非主條成語", "非主條成語"),
            ],
        ),
    ]
}

#[test]
fn an_idiom_shows_its_usage_and_a_secondary_one_only_its_senses() {
    let rows = idioms();
    let dictionary = imported(
        "dict_idioms_2020_20260929.xlsx",
        &workbook(&rows_of(&IDIOMS_HEADER, rows)),
    );
    assert_eq!(dictionary.name(), IDIOMS);
    assert_eq!(
        dictionary.look_up("一毛不拔")[0].reading(),
        Some("yī máo bù bá")
    );
    assert_eq!(
        drawn(&dictionary, "一毛不拔"),
        [
            (0, "ㄧ\u{3000}ㄇㄠˊ\u{3000}ㄅㄨˋ\u{3000}ㄅㄚˊ".to_owned()),
            (
                0,
                "（變） ㄧˋ\u{3000}ㄇㄠˊ\u{3000}ㄅㄨˋ\u{3000}ㄅㄚˊ  yì máo bù bá".to_owned()
            ),
            (0, "比喻自私自利。".to_owned()),
            (0, "語義說明 形容人非常吝嗇。貶義。".to_owned()),
            (0, "使用類別 用在「吝嗇愛財」的表述上。".to_owned()),
            (0, "例句".to_owned()),
            (1, "他就像隻鐵公雞，一毛不拔。".to_owned()),
            (1, "這種人真是一毛不拔的吝嗇鬼。".to_owned()),
            (0, "近義成語".to_owned()),
            (1, "愛財如命".to_owned()),
        ]
    );
    assert_eq!(
        drawn(&dictionary, "游刃有餘"),
        [(0, "即「遊刃有餘」。見「遊刃有餘」條。".to_owned())]
    );
}

/// The ministry's own releases, as `langdu fetch` leaves them in
/// `data/moe/`: every row kept, and a word of each found.
#[test]
#[ignore = "needs the ministry's dictionaries fetched"]
fn the_ministrys_releases_read_whole() {
    // Rows, a word, and a polyphone's first reading as the ministry numbers
    // it (一), which the sheet's own order does not put first.
    let releases = [
        (
            "dict_concised_2014_20260929.zip",
            45_178,
            "罷了",
            Some(("行", "xíng")),
        ),
        (
            "dict_revised_2015_20260929.zip",
            163_909,
            "巴比倫",
            Some(("行", "xíng")),
        ),
        ("dict_idioms_2020_20260929.zip", 5_489, "一毛不拔", None),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/moe");
    for (file, rows, word, polyphone) in releases {
        let bytes = std::fs::read(dir.join(file)).expect("fetched");
        let dictionary = imported(file, &bytes);
        assert_eq!(dictionary.entry_count(), rows, "{file}");
        assert!(!dictionary.look_up(word).is_empty(), "{word} in {file}");
        if let Some((polyphone, first)) = polyphone {
            let reading = dictionary.look_up(polyphone)[0].reading();
            assert_eq!(reading, Some(first), "{polyphone} in {file}");
        }
    }
}
