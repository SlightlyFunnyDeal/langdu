use super::*;

fn traditional(text: &str) -> String {
    respelled(text, Script::Traditional).0
}

/// Each text beside what it is written as before the rule files, which
/// write out what digits are left.
fn assert_written(rows: &[(&str, &str)]) {
    for (text, written) in rows {
        assert_eq!(traditional(text), *written, "for {text}");
    }
}

fn assert_kept(texts: &[&str]) {
    for text in texts {
        assert_eq!(traditional(text), *text);
    }
}

#[test]
fn a_grouped_number_is_one_number() {
    assert_written(&[
        ("1,250元", "1250元"),
        ("共12,345,678人", "共12345678人"),
        ("1,250.75元", "1250.75元"),
        ("漲1,250%", "漲1250%"),
    ]);
    assert_kept(&["3,5", "1,25", "1234,567", "0,250", "1,250,00", "1，250"]);
}

#[test]
fn a_clock_time_is_said_with_its_units() {
    assert_written(&[
        ("早上8:30起床", "早上8點30分起床"),
        ("08:05", "8點05分"),
        ("14:00。", "14點。"),
        ("0:45", "0點45分"),
        ("2:30", "兩點30分"),
        ("8：30", "8點30分"),
        ("06:30-07:00", "6點30分到7點"),
    ]);
    assert_kept(&["25:10", "8:60", "3:2", "12:34:56", "12:12-14", "8:305"]);
}

#[test]
fn two_of_something_is_not_the_numeral() {
    assert_written(&[
        ("我有2個朋友", "我有兩個朋友"),
        ("共2萬8000名", "共兩萬8000名"),
        ("等了 2 小時", "等了 兩 小時"),
        ("5男、2位女", "5男、兩位女"),
        ("2年前", "兩年前"),
    ]);
    assert_kept(&[
        "第2章",
        "第2個",
        "第 2 個",
        "12個",
        "2.5個",
        "1、2個",
        "2月2日",
        "2年級",
        "2樓",
        "B2個",
    ]);
}

#[test]
fn a_phone_number_is_read_out_a_digit_at_a_time() {
    assert_written(&[
        ("0912-345-678", "零九一二,三四五,六七八"),
        ("電話0912345678。", "電話零九一二三四五六七八。"),
        ("(02)2345-6789", "零二,二三四五,六七八九"),
        ("（02） 2345-6789", "零二,二三四五,六七八九"),
        ("0912 345 678 20人", "零九一二,三四五,六七八 20人"),
        ("13800138000", "一三八零零一三八零零零"),
        ("請打110。", "請打一一零。"),
        ("撥119報案", "撥一一九報案"),
    ]);
    assert_kept(&[
        "110人",
        "民國110年",
        "1100元",
        "打110分",
        "撥120萬元",
        "0.12345678",
        "(02)",
        "12345678",
        "02-2345-6789-1",
        "100-200-30000",
    ]);
}

#[test]
fn a_range_has_the_word_between_its_ends() {
    assert_written(&[
        ("10-12人", "10到12人"),
        ("10,000-13,000名", "10000到13000名"),
        ("1.5~2.5倍", "1.5到2.5倍"),
        ("2-3個", "2到3個"),
        ("第2–3章", "第2到3章"),
        ("共10-12.", "共10到12."),
    ]);
    assert_kept(&[
        "2-1",
        "100-16-3",
        "2026-12-04",
        "COVID-19",
        "B2-3",
        "05-12",
        "12/21~27",
        "12.14-12.20.1",
        "2026.12.10-12.20",
        "10-",
    ]);
}

#[test]
fn full_width_letters_and_digits_are_ascii_and_so_is_a_typeset_apostrophe() {
    assert_written(&[("ＡＩ與２０２６年", "AI與2026年"), ("don’t", "don't")]);
}

#[test]
fn what_is_written_is_in_the_script_asked_for() {
    let simplified = |text| respelled(text, Script::Simplified).0;

    assert_eq!(simplified("2\u{4e2a}"), "\u{4e24}\u{4e2a}");
    assert_eq!(simplified("8:30"), "8\u{70b9}30分");
    assert_eq!(simplified("打110"), "打幺幺零");
    // The per cent rule after this one still finds the whole number.
    for script in [Script::Traditional, Script::Simplified] {
        assert!(crate::tts::text::is_in_a_number(script.pair()));
    }
}

#[test]
fn what_is_written_is_read_where_its_number_is() {
    let (written, read) = respelled("共1,250人", Script::Traditional);
    assert_eq!(written, "共1250人");
    assert_eq!(read, [3, 3, 3, 4, 6, 7, 8, 11, 11, 11]);

    let (written, read) = respelled("8:30-9:00", Script::Traditional);
    assert_eq!(written, "8點30分到9點");
    assert_eq!(read, [1, 2, 2, 2, 3, 4, 4, 4, 4, 5, 5, 5, 6, 7, 7, 7]);
    assert_eq!(respelled("", Script::Traditional), (String::new(), vec![]));
}
