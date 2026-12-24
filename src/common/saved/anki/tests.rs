use super::{Card, rendered};

fn card() -> Card {
    Card {
        word: "一起".to_owned(),
        reading: "yī qǐ".to_owned(),
        definition: vec!["together".to_owned(), "in the same place".to_owned()],
        sentence: "我們一起去公園。".to_owned(),
        english: "We go to the park together.".to_owned(),
        audio: Some("langdu-0123456789abcdef.opus".to_owned()),
        source: "小說 · 第一章".to_owned(),
        book: "小說 上卷".to_owned(),
    }
}

fn rows(file: &str) -> Vec<Vec<&str>> {
    file.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
        .collect()
}

#[test]
fn the_file_opens_with_the_headers_anki_reads() {
    let file = rendered(&[card()]);

    let headers: Vec<&str> = file
        .lines()
        .take_while(|line| line.starts_with('#'))
        .collect();
    assert_eq!(
        headers,
        [
            "#separator:tab",
            "#html:true",
            "#notetype:langdu",
            "#columns:Word\tReading\tDefinition\tSentence\tEnglish\tAudio\tSource\tTags",
            "#tags column:8",
        ]
    );
}

#[test]
fn a_card_is_one_row_of_eight_fields() {
    let file = rendered(&[card(), card()]);

    let rows = rows(&file);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0],
        [
            "一起",
            "yī qǐ",
            "together<br>in the same place",
            "我們<b>一起</b>去公園。",
            "We go to the park together.",
            "[sound:langdu-0123456789abcdef.opus]",
            "小說 · 第一章",
            "langdu 小說_上卷",
        ]
    );
}

/// The file is HTML, so what a dictionary wrote as text has to stay text,
/// and a field opening with a quote would be read as quoted.
#[test]
fn markup_and_quotes_in_a_field_are_escaped() {
    let mut odd = card();
    odd.definition = vec!["\"a\" <b> & c\td".to_owned()];
    odd.sentence = "<一起>".to_owned();

    let file = rendered(&[odd]);

    let row = &rows(&file)[0];
    assert_eq!(row.len(), 8);
    assert_eq!(row[2], "&quot;a&quot; &lt;b&gt; &amp; c d");
    assert_eq!(row[3], "&lt;<b>一起</b>&gt;");
}

#[test]
fn a_card_with_no_audio_and_no_book_leaves_them_out() {
    let mut bare = card();
    bare.audio = None;
    bare.book = String::new();

    let file = rendered(&[bare]);

    let row = &rows(&file)[0];
    assert_eq!(row[5], "");
    assert_eq!(row[7], "langdu");
}

/// A word read two ways is headed by each reading: pinyin in tone marks,
/// and anything else as it is written.
#[test]
fn a_heading_is_rendered_only_where_it_is_pinyin() {
    use crate::common::saved::tests::saved;
    use crate::dictionary::{Body, Builder, RunKind};
    use crate::reader::Found;

    let word = saved("食", "");
    for (is_as_written, headings) in [(true, ["siid5", "shid2"]), (false, ["siid", "shíd"])] {
        let mut builder = Builder::new("客語");
        for reading in ["siid5", "shid2"] {
            let mut body = Body::new();
            body.push(RunKind::Plain, "吃。");
            builder.push(["食"], Some(reading), body).expect("it fits");
        }
        let dictionary = builder.finish().expect("entries").dictionary;
        let found = Found {
            dictionary: "客語",
            is_as_written,
            entries: dictionary.look_up("食"),
        };
        let card = Card::of(&word, String::new(), Some(&found));
        assert_eq!(card.definition, [headings[0], "吃。", headings[1], "吃。"]);
    }
}
