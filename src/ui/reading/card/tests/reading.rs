use super::*;

/// The heading, with the 🔊 at its end left off, and the body of `word` in
/// `dictionary`, by what is shown of its reading.
fn card(dictionary: &Dictionary, word: &str, reading: CardReading) -> (String, Vec<String>) {
    let theme = Theme::default();
    let head = Head {
        reading,
        ..head(word, false, false)
    };
    let found = found(dictionary, word);
    let heading = heading(&head, &found, 0, 40, &theme).to_string();
    let heading = heading.trim_end_matches(SPEAK_MARK).trim_end().to_owned();
    let body = body(&found, 0, (&head, 40), &theme);
    (heading, body.iter().map(ToString::to_string).collect())
}

/// What each choice draws, in the order they are offered.
fn cards(dictionary: &Dictionary, word: &str) -> [(String, Vec<String>); 4] {
    CardReading::ALL.map(|reading| card(dictionary, word, reading))
}

fn drawn(heading: &str, body: &[&str]) -> (String, Vec<String>) {
    let body = body.iter().map(|line| (*line).to_owned()).collect();
    (heading.to_owned(), body)
}

#[test]
fn a_word_read_one_way_is_headed_as_chosen() {
    assert_eq!(
        cards(&dictionary(), "天氣"),
        [
            drawn("天氣", &["weather"]),
            drawn("天氣  tiān qì", &["weather"]),
            drawn("天氣  ㄊㄧㄢ ㄑㄧˋ", &["weather"]),
            drawn("天氣  tiān qì", &["ㄊㄧㄢ ㄑㄧˋ", "weather"]),
        ]
    );
}

/// Each reading heads its own senses in the script chosen, and with none
/// chosen a blank line still keeps the senses of one from the next's.
#[test]
fn a_word_read_two_ways_has_each_reading_as_chosen() {
    assert_eq!(
        cards(&dictionary(), "好"),
        [
            drawn("好", &["good", "", "to be fond of"]),
            drawn("好  hǎo · hào", &["hǎo", "good", "hào", "to be fond of"]),
            drawn(
                "好  ㄏㄠˇ · ㄏㄠˋ",
                &["ㄏㄠˇ", "good", "ㄏㄠˋ", "to be fond of"]
            ),
            drawn(
                "好  hǎo · hào",
                &["hǎo  ㄏㄠˇ", "good", "hào  ㄏㄠˋ", "to be fond of"]
            ),
        ]
    );
}

/// A reading with no zhuyin is drawn as it is in pinyin, once, and one that
/// is not in pinyin at all is hidden with the rest.
#[test]
fn a_reading_without_zhuyin_is_drawn_as_it_stands() {
    let latin = built(&[("卡拉OK", "ka3 la1 O K", "karaoke")], false);
    let pinyin = drawn("卡拉OK  kǎ lā O K", &["karaoke"]);
    let hidden = drawn("卡拉OK", &["karaoke"]);
    assert_eq!(
        cards(&latin, "卡拉OK"),
        [hidden, pinyin.clone(), pinyin.clone(), pinyin]
    );

    let hakka = as_written();
    let written = drawn("間房  gien24 fong11", &["sense"]);
    let hidden = drawn("間房", &["sense"]);
    assert_eq!(
        cards(&hakka, "間房"),
        [hidden, written.clone(), written.clone(), written]
    );
}

/// An entry that prints its own zhuyin keeps it whatever is chosen, and none
/// is put over it.
#[test]
fn an_entry_that_opens_in_zhuyin_is_not_given_it_again() {
    let mut builder = Builder::new("test");
    for (word, reading, printed, sense) in [
        ("罷了", "bà le", "ㄅㄚˋ\u{3000}˙ㄌㄜ", "算了"),
        ("行", "xíng", "ㄒㄧㄥˊ", "走"),
        ("行", "háng", "ㄏㄤˊ", "排列"),
    ] {
        let mut body = Body::new();
        body.push(RunKind::Plain, printed);
        body.line(0);
        body.push(RunKind::Plain, sense);
        builder.push([word], Some(reading), body).expect("it fits");
    }
    let ministry = builder.finish().expect("entries").dictionary;

    let once = ["ㄅㄚˋ\u{3000}˙ㄌㄜ", "算了"];
    assert_eq!(
        cards(&ministry, "罷了"),
        [
            drawn("罷了", &once),
            drawn("罷了  bà le", &once),
            drawn("罷了  ㄅㄚˋ ˙ㄌㄜ", &once),
            drawn("罷了  bà le", &once),
        ]
    );
    let apart = ["ㄒㄧㄥˊ", "走", "", "ㄏㄤˊ", "排列"];
    let labelled = ["xíng", "ㄒㄧㄥˊ", "走", "háng", "ㄏㄤˊ", "排列"];
    assert_eq!(
        cards(&ministry, "行"),
        [
            drawn("行", &apart),
            drawn("行  xíng · háng", &labelled),
            drawn("行  ㄒㄧㄥˊ · ㄏㄤˊ", &apart),
            drawn("行  xíng · háng", &labelled),
        ]
    );
}

/// 兒 stands against the syllable it ends, a proverb's comma is kept, and
/// two readings that differ in a capital come to one zhuyin.
#[test]
fn a_reading_in_zhuyin_is_joined_as_the_ministry_joins_it() {
    let entries = [
        ("玩兒", "wan2 r5", "to play"),
        ("一，二", "yi1 , er4", "one, two"),
        ("清", "Qing1", "surname"),
        ("清", "qing1", "clear"),
    ];
    let dictionary = built(&entries, false);
    let heading = |word| card(&dictionary, word, CardReading::Zhuyin).0;
    assert_eq!(heading("玩兒"), "玩兒  ㄨㄢˊㄦ");
    assert_eq!(heading("一，二"), "一，二  ㄧ , ㄦˋ");
    assert_eq!(heading("清"), "清  ㄑㄧㄥ");
}

/// Zhuyin takes its tones' colours as its pinyin does.
#[test]
fn zhuyin_takes_its_tones_colours() {
    let dictionary = dictionary();
    let theme = Theme::default();
    let head = Head {
        reading: CardReading::Both,
        ..head("天氣", false, true)
    };
    let drawn = body(&found(&dictionary, "天氣"), 0, (&head, 40), &theme);
    let colours: Vec<Style> = (drawn[0].spans.iter())
        .filter(|span| span.content != " ")
        .map(|span| span.style)
        .collect();
    assert_eq!(colours, [theme.tones[0], theme.tones[3]]);
}
