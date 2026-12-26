use super::{SavedWord, Words};

pub(super) fn saved(word: &str, sentence: &str) -> SavedWord {
    SavedWord {
        word: word.to_owned(),
        sentence: sentence.to_owned(),
        book: "小說".to_owned(),
        chapter: "第一章".to_owned(),
        origin: "/books/novel.epub".to_owned(),
        chapter_index: 2,
        offset: 36,
        saved_at: 1_795_000_000,
    }
}

#[test]
fn a_list_written_down_reads_back_the_same() {
    let mut words = Words::default();
    words.toggle(saved("一起", "我們一起去公園。"));
    words.toggle(saved("天氣", "今天天氣很好。"));

    assert_eq!(Words::parsed(&words.rendered()), words);
}

/// A title is whatever a book says it is, and a tab or a line break in one
/// would otherwise end its field or its line.
#[test]
fn a_tab_or_a_line_break_in_a_field_is_kept_as_a_space() {
    let mut odd = saved("一起", "我們一起去公園。");
    odd.book = "上\t下\n卷".to_owned();
    let mut words = Words::default();
    words.toggle(odd);

    let read = Words::parsed(&words.rendered());

    assert_eq!(read.saved().len(), 1);
    assert_eq!(read.saved()[0].book, "上 下 卷");
}

#[test]
fn saving_a_word_again_takes_it_off() {
    let mut words = Words::default();

    assert!(words.toggle(saved("一起", "我們一起去公園。")));
    assert!(words.holds("一起"));
    assert!(!words.toggle(saved("一起", "他們一起回家。")));

    assert!(!words.holds("一起"));
    assert_eq!(words.saved(), []);
}

/// Words taken in twice are there once, and one saved already keeps the
/// sentence it was saved from.
#[test]
fn words_taken_in_leave_out_those_already_there() {
    let mut words = Words::default();
    words.toggle(saved("一起", "我們一起去公園。"));
    let mut others = Words::default();
    others.toggle(saved("天氣", "今天天氣很好。"));
    others.toggle(saved("一起", "他們一起回家。"));

    assert_eq!(words.take_in(others.clone()), 1);
    assert_eq!(words.take_in(others), 0);

    let read: Vec<&str> = words
        .saved()
        .iter()
        .map(|saved| saved.sentence.as_str())
        .collect();
    assert_eq!(read, ["我們一起去公園。", "今天天氣很好。"]);
}

/// A list another version wrote, or a reader edited, must survive being
/// saved to: what is not read is written back as it was.
#[test]
fn a_line_that_is_no_saved_word_is_kept_and_written_back() {
    let mut words = Words::default();
    words.toggle(saved("一起", "我們一起去公園。"));
    let file = format!("not a word\n{}一\t二\t三\n", words.rendered());

    let mut read = Words::parsed(&file);
    assert_eq!(read.saved(), words.saved());
    read.toggle(saved("天氣", "今天天氣很好。"));

    let written = read.rendered();
    assert!(written.contains("not a word\n"), "{written}");
    assert!(written.contains("一\t二\t三\n"), "{written}");
    assert_eq!(Words::parsed(&written), read);
}

#[test]
fn a_word_says_where_it_was_met_by_what_it_has() {
    let mut met = saved("一起", "我們一起去公園。");
    assert_eq!(met.source(), "小說 · 第一章");

    met.chapter = "小說".to_owned();
    assert_eq!(met.source(), "小說");

    met.chapter = String::new();
    assert_eq!(met.source(), "小說");
}
