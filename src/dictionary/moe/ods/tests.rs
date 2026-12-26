//! Reading an ods, from small ones written here as the ministry's two
//! generators write theirs.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use super::*;
use crate::dictionary::Dictionary;
use crate::dictionary::import::Imported;

/// What a `content.xml` opens and closes with.
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
    <office:document-content \
    xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
    xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
    xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\
    <office:body><office:spreadsheet>";
const TAIL: &str = "</office:spreadsheet></office:body></office:document-content>";

/// The day the fixtures' sheets are written, which is not the day a test
/// runs.
const WRITTEN: (u16, u8, u8) = (2026, 10, 20);

/// An ods whose sheets are `sheets`, as XML, written on [`WRITTEN`].
pub fn zipped(sheets: &str) -> Vec<u8> {
    let (year, month, day) = WRITTEN;
    let date = zip::DateTime::from_date_and_time(year, month, day, 16, 39, 30).expect("a date");
    let options = zip::write::SimpleFileOptions::default().last_modified_time(date);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let files = [
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        (CONTENT, &format!("{HEAD}{sheets}{TAIL}")),
    ];
    for (name, text) in files {
        zip.start_file(name, options).expect("a file starts");
        zip.write_all(text.as_bytes()).expect("it is written");
    }
    zip.finish().expect("the zip closes").into_inner()
}

/// An ods of `sheets`, each a name and its rows, with its cells as the
/// Taiwanese dictionary's generator writes them: digits alone as a number
/// with no text, nothing as an empty paragraph, anything else a paragraph.
pub fn workbook(sheets: &[(&str, Vec<Vec<&str>>)]) -> Vec<u8> {
    let mut xml = String::new();
    for (name, rows) in sheets {
        write!(xml, "<table:table table:name=\"{name}\">").expect("a string takes it");
        for row in rows {
            xml.push_str("<table:table-row>");
            for cell in row {
                xml.push_str(&written(cell));
            }
            xml.push_str("</table:table-row>");
        }
        xml.push_str("</table:table>");
    }
    zipped(&xml)
}

fn written(cell: &str) -> String {
    if cell.is_empty() {
        return "<table:table-cell office:value-type=\"string\"><text:p/></table:table-cell>"
            .to_owned();
    }
    if cell.bytes().all(|byte| byte.is_ascii_digit()) {
        return format!("<table:table-cell office:value=\"{cell}\" office:value-type=\"float\"/>");
    }
    format!(
        "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>",
        quick_xml::escape::escape(cell)
    )
}

/// What importing the file called `name` gives.
pub fn imported(name: &str, bytes: &[u8]) -> Imported {
    Dictionary::import(&[Named { name, bytes }], None).expect("it imports")
}

/// Each line of the entry of `word` that comes `nth`, with its indent.
pub fn drawn(dictionary: &Dictionary, word: &str, nth: usize) -> Vec<(u8, String)> {
    dictionary.look_up(word)[nth]
        .lines()
        .map(|line| (line.indent, line.text()))
        .collect()
}

/// Lines as [`drawn`] gives them, to hold one's against.
pub fn lines(lines: &[(u8, &str)]) -> Vec<(u8, String)> {
    (lines.iter())
        .map(|&(at, line)| (at, line.to_owned()))
        .collect()
}

/// Every row of `bytes`: its sheet, and its cells by column.
fn read(bytes: &[u8]) -> Vec<(String, Vec<(usize, String)>)> {
    let mut all = Vec::new();
    let file = Named {
        name: "sheets.ods",
        bytes,
    };
    rows(file, |sheet, row| {
        let cells = row.cells().map(|(at, text)| (at, text.to_owned()));
        all.push((sheet.to_owned(), cells.collect()));
        Ok(())
    })
    .expect("it reads");
    all
}

fn cells(row: &[(usize, &str)]) -> Vec<(usize, String)> {
    row.iter()
        .map(|&(at, text)| (at, text.to_owned()))
        .collect()
}

/// Rows copied from the ministry's files: the Taiwanese dictionary's
/// generator writes an id as a value with no text, an empty cell as an
/// empty paragraph and a second space as an element; the Hakka one's styles
/// every cell and writes a line break as one.
#[test]
fn a_row_is_read_by_column_as_each_generator_writes_it() {
    let taigi = "<table:table table:name=\"詞目\"><table:table-row>\
        <table:table-cell office:value=\"11386\" office:value-type=\"float\"/>\
        <table:table-cell office:value-type=\"string\"><text:p>單字不成詞者</text:p></table:table-cell>\
        <table:table-cell office:value-type=\"string\"><text:p/></table:table-cell>\
        <table:table-cell office:value-type=\"string\"><text:p>Ài hue liân ki ài, \
        <text:s/>thiànn tsa-bóo-kiánn</text:p></table:table-cell>\
        </table:table-row></table:table>";
    let hakka = "<table:table table:name=\"Exported data\"><table:table-row>\
        <table:table-cell office:value-type=\"string\" table:style-name=\"ds1\">\
        <text:p>1</text:p></table:table-cell>\
        <table:table-cell office:value-type=\"string\" table:style-name=\"ds1\">\
        <text:p>聲母索引/01 四縣/b/au/陰平(1/ˊ/24)\n詞目分類索引/表情動作</text:p></table:table-cell>\
        <table:table-cell office:value-type=\"string\" table:style-name=\"ds1\">\
        <text:p>&lt;一&gt; &amp; 二</text:p></table:table-cell>\
        </table:table-row></table:table>";
    let read = read(&zipped(&format!("{taigi}{hakka}")));
    let expected = [
        (
            "詞目".to_owned(),
            cells(&[
                (0, "11386"),
                (1, "單字不成詞者"),
                (3, "Ài hue liân ki ài,  thiànn tsa-bóo-kiánn"),
            ]),
        ),
        (
            "Exported data".to_owned(),
            cells(&[
                (0, "1"),
                (
                    1,
                    "聲母索引/01 四縣/b/au/陰平(1/ˊ/24)\n詞目分類索引/表情動作",
                ),
                (2, "<一> & 二"),
            ]),
        ),
    ];
    assert_eq!(read, expected);
}

/// What a spreadsheet writes when it saves one again: a cell said once for
/// a run of columns, a cell of two paragraphs or a break, a number with
/// its text beside it, and rows of nothing, which are not rows.
#[test]
fn a_file_saved_again_by_a_spreadsheet_reads_the_same() {
    let sheet = "<table:table table:name=\"s\"><table:table-row>\
        <table:table-cell table:number-columns-repeated=\"2\"><text:p>x</text:p></table:table-cell>\
        <table:table-cell table:number-columns-repeated=\"3\"/>\
        <table:table-cell office:value=\"7\"><text:p>七</text:p></table:table-cell>\
        <table:covered-table-cell/>\
        <table:table-cell><text:p>a</text:p><text:p>b<text:line-break/>c<text:tab/>d\
        <text:s text:c=\"3\"/>e</text:p></table:table-cell>\
        </table:table-row>\
        <table:table-row table:number-rows-repeated=\"1048570\">\
        <table:table-cell table:number-columns-repeated=\"16384\"/></table:table-row>\
        <table:table-row/></table:table>";
    let expected = cells(&[(0, "x"), (1, "x"), (5, "七"), (7, "a\nb\nc\td   e")]);
    assert_eq!(read(&zipped(sheet)), [("s".to_owned(), expected)]);
}

/// A cell that says it stands for more columns than any sheet has is read
/// into a bounded few, so a file cannot ask for memory by a number, nor
/// for a column past the last there is.
#[test]
fn a_cell_repeated_past_any_sheet_is_read_into_a_bounded_run() {
    let sheet = "<table:table table:name=\"s\"><table:table-row>\
        <table:table-cell table:number-columns-repeated=\"4000000000\"><text:p>x</text:p>\
        </table:table-cell><table:table-cell><text:p>y</text:p></table:table-cell>\
        </table:table-row></table:table>";
    let read = read(&zipped(sheet));
    assert_eq!(read[0].1.len(), MOST_REPEATS + 1);
    assert_eq!(read[0].1.last(), Some(&(4_000_000_000, "y".to_owned())));

    let last = usize::MAX;
    let sheet = format!(
        "<table:table table:name=\"s\"><table:table-row>\
         <table:table-cell table:number-columns-repeated=\"{last}\"/>\
         <table:table-cell table:number-columns-repeated=\"2\"><text:p>z</text:p>\
         </table:table-cell></table:table-row></table:table>"
    );
    let read = self::read(&zipped(&sheet));
    assert_eq!(read[0].1, cells(&[(last, "z"), (last, "z")]));
}

#[test]
fn the_release_is_the_day_the_sheets_were_written() {
    let bytes = zipped("");
    let file = |bytes| Named {
        name: "sheets.ods",
        bytes,
    };
    assert_eq!(release(file(&bytes)).as_deref(), Some("20261020"));
    assert_eq!(release(file(b"not a zip")), None);
}

#[test]
fn what_is_no_ods_is_refused_by_name() {
    let no_sheets = crate::dictionary::moe::tests::zipped(&[("mimetype", b"")]);
    let cut_short = zipped("<table:table table:name=\"s\"><table:table-row></oops>");
    for bytes in [b"not a zip".to_vec(), no_sheets, cut_short] {
        let file = Named {
            name: "sheets.ods",
            bytes: &bytes,
        };
        let error = rows(file, |_, _| Ok(())).expect_err("not an ods");
        let Error::Unreadable(reason) = error else {
            panic!("not refused as unreadable: {error}");
        };
        assert!(reason.starts_with("sheets.ods: "), "{reason}");
    }
}

/// A file of the ministry's, where `langdu fetch` leaves it, read as the
/// file called `name`.
fn fetched(file: &str, name: &str) -> Imported {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/moe");
    imported(name, &std::fs::read(dir.join(file)).expect("fetched"))
}

/// The Taiwanese dictionary is written again each night, so it is held to
/// floors, and to words that have long stood.
#[test]
#[ignore = "needs data/moe/taigi"]
fn the_ministrys_taiwanese_dictionary_reads_whole() {
    let taigi = fetched("taigi/kautian.ods", "kautian.ods");
    let count = taigi.dictionary.entry_count();
    assert_eq!(taigi.dictionary.name(), "臺灣台語常用詞辭典");
    assert!(
        count > 29_000 && taigi.skipped < 100,
        "{count}, {}",
        taigi.skipped
    );
    let has = |word: &str, line: (u8, &str)| {
        let found = taigi.dictionary.look_up(word);
        let line = (line.0, line.1.to_owned());
        let is_drawn =
            (0..found.len()).any(|nth| drawn(&taigi.dictionary, word, nth).contains(&line));
        assert!(is_drawn, "{word} has no line {line:?}");
    };
    has("一", (1, "一蕊花"));
    has("一", (2, "tsi̍t luí hue"));
    has("蜀", (0, "異用字 蜀"));
    has("人品", (0, "臺華共同詞"));
    has("一概", (0, "又唸作 it-kài"));
    has("人面", (0, "近義 人頭"));
    has("乜", (0, "【替】"));
}

/// The six Hakka files are pinned, so every row is accounted for: an
/// entry, or one of the few with a reading and no text.
#[test]
#[ignore = "needs data/moe/hakka"]
fn the_ministrys_hakka_dictionaries_read_whole() {
    let dialects = [
        ("sixian", "四縣腔", 18_396),
        ("hailu", "海陸腔", 18_333),
        ("dapu", "大埔腔", 18_265),
        ("raoping", "饒平腔", 18_505),
        ("zhaoan", "詔安腔", 17_280),
        ("nansixian", "南四縣腔", 18_648),
    ];
    for (file, dialect, rows) in dialects {
        let name = format!("{dialect}詞條詞目文字.ods");
        let hakka = fetched(&format!("hakka/{file}.ods"), &name);
        assert_eq!(
            hakka.dictionary.name(),
            format!("臺灣客語辭典（{dialect}）")
        );
        assert_eq!(
            hakka.dictionary.entry_count() + hakka.skipped,
            rows,
            "{dialect}"
        );
        assert!(hakka.skipped < 300, "{dialect}: {}", hakka.skipped);
        let reading = hakka.dictionary.look_up("食")[0].reading();
        assert!(reading.is_some_and(|reading| reading.ends_with(char::is_numeric)));
    }
}
