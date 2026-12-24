//! A dictionary whose readings are not pinyin, among those that are.

use crate::dictionary::{Body, Builder, CEDICT, Dictionary, RunKind};
use crate::reader::Reader;

/// CC-CEDICT holding one word, so the others are left to the shelf.
const CEDICT_ONE: &[u8] = "天氣 天气 [tian1 qi4] /weather/\n".as_bytes();

fn dictionary(name: &str, entries: &[(&str, &str)], is_as_written: bool) -> Dictionary {
    let mut builder = Builder::new(name);
    if is_as_written {
        builder.as_written();
    }
    for (word, reading) in entries {
        let mut body = Body::new();
        body.push(RunKind::Plain, "sense");
        builder.push([*word], Some(reading), body).expect("it fits");
    }
    builder.finish().expect("it holds entries").dictionary
}

/// A Hakka dictionary first on the shelf, then one in pinyin.
fn reader() -> Reader {
    let cedict = Dictionary::from_cedict(CEDICT_ONE, CEDICT).expect("the fixture parses");
    let hakka = dictionary(
        "客語",
        &[("阿姆", "a24 me24"), ("間房", "gien24 fong11")],
        true,
    );
    let mandarin = dictionary("國語", &[("阿姆", "a1 mu3")], false);
    Reader::gathered(0, true, [(0, cedict), (1, hakka), (2, mandarin)]).expect("CC-CEDICT arrived")
}

#[test]
fn a_dictionary_says_whether_its_readings_are_as_written() {
    let reader = reader();
    let found = reader.look_up("阿姆", &[]);
    let said: Vec<(&str, bool)> = (found.iter())
        .map(|found| (found.dictionary, found.is_as_written))
        .collect();
    assert_eq!(said, [("客語", true), ("國語", false)]);
}

/// The line with room for a reading takes pinyin before anything else,
/// wherever its dictionary stands, and the other only where it is all
/// there is, with its digits left as they are.
#[test]
fn a_reading_in_pinyin_is_taken_before_one_that_is_not() {
    let reader = reader();
    assert_eq!(reader.reading("阿姆", &[]).as_deref(), Some("ā mǔ"));
    assert_eq!(
        reader.reading("間房", &[]).as_deref(),
        Some("gien24 fong11")
    );
    assert_eq!(reader.reading("天氣", &[]).as_deref(), Some("tiān qì"));
}

/// The list can be reordered after the reader is built, so the order asked
/// for wins; a dictionary it leaves out answers after those it names.
#[test]
fn the_dictionaries_answer_in_the_order_asked_for() {
    let reader = reader();
    let names = |order: &[&str]| -> Vec<String> {
        (reader.look_up("阿姆", order).iter())
            .map(|found| found.dictionary.to_owned())
            .collect()
    };
    assert_eq!(names(&["客語", "國語"]), ["客語", "國語"]);
    assert_eq!(names(&["國語", CEDICT, "客語"]), ["國語", "客語"]);
    assert_eq!(names(&["國語"]), ["國語", "客語"]);
}

#[test]
fn a_reading_follows_the_order_asked_for() {
    let cedict = Dictionary::from_cedict(CEDICT_ONE, CEDICT).expect("the fixture parses");
    let mainland = dictionary("現漢", &[("垃圾", "la1 ji1"), ("天氣", "tian1 qi5")], false);
    let taiwan = dictionary("國語", &[("垃圾", "le4 se4")], false);
    let reader = Reader::gathered(0, true, [(0, cedict), (1, mainland), (2, taiwan)])
        .expect("CC-CEDICT arrived");

    let reading = |word, order: &[&str]| reader.reading(word, order);
    assert_eq!(reading("垃圾", &["現漢", "國語"]).as_deref(), Some("lā jī"));
    assert_eq!(reading("垃圾", &["國語", "現漢"]).as_deref(), Some("lè sè"));
    // CC-CEDICT's comes first wherever the list puts it.
    let last = ["現漢", CEDICT];
    assert_eq!(reading("天氣", &last).as_deref(), Some("tiān qì"));
}
