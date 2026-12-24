mod reading;

use super::reading::{Tones, toned};
use super::*;
use crate::dictionary::{Body, Builder, Dictionary};

/// A dictionary of `entries`, each a word, its reading and its sense, with
/// its readings in pinyin or, where `is_as_written`, in something else.
fn built(entries: &[(&str, &str, &str)], is_as_written: bool) -> Dictionary {
    let mut builder = Builder::new("test");
    if is_as_written {
        builder.as_written();
    }
    for (word, reading, sense) in entries {
        let mut body = Body::new();
        body.push(RunKind::Plain, sense);
        builder.push([*word], Some(reading), body).expect("it fits");
    }
    builder.finish().expect("entries").dictionary
}

/// 好 read hǎo and hào, and 天氣 read one way.
fn dictionary() -> Dictionary {
    let entries = [
        ("好", "hao3", "good"),
        ("好", "hao4", "to be fond of"),
        ("天氣", "tian1 qi4", "weather"),
    ];
    built(&entries, false)
}

fn found<'a>(dictionary: &'a Dictionary, word: &str) -> Vec<Found<'a>> {
    vec![Found {
        dictionary: "test",
        is_as_written: dictionary.is_as_written(),
        entries: dictionary.look_up(word),
    }]
}

fn head(word: &str, is_saved: bool, is_toned: bool) -> Head<'_> {
    Head {
        word,
        is_saved,
        is_toned,
        reading: CardReading::Pinyin,
    }
}

/// The heading names the word, every reading the dictionary gives it,
/// and ends in the speaker at the card's right.
#[test]
fn the_heading_names_the_word_and_its_readings() {
    let dictionary = dictionary();
    let theme = Theme::default();
    let line = heading(
        &head("好", true, false),
        &found(&dictionary, "好"),
        0,
        30,
        &theme,
    );
    let said = line.to_string();
    assert!(said.starts_with("★ 好  hǎo · hào"), "{said}");
    assert!(said.ends_with("🔊"), "{said}");
    assert_eq!(display_width(&said), 30);
}

/// With the page's tones on, each syllable takes its tone's colour;
/// with them off, the heading's.
#[test]
fn a_reading_takes_its_tones_colours_as_the_page_does() {
    let dictionary = dictionary();
    let theme = Theme::default();
    let weather = found(&dictionary, "天氣");
    let toned = heading(&head("天氣", false, true), &weather, 0, 30, &theme);
    let style_of = |line: &Line<'_>, text: &str| {
        line.spans
            .iter()
            .find(|span| span.content == text)
            .map(|span| span.style)
    };
    assert_eq!(style_of(&toned, "tiān"), Some(theme.tones[0]));
    assert_eq!(style_of(&toned, "qì"), Some(theme.tones[3]));
    let plain = heading(&head("天氣", false, false), &weather, 0, 30, &theme);
    assert_eq!(style_of(&plain, "tiān"), Some(theme.heading));
}

/// A reading written with marks takes the tone of a syllable's one
/// mark where it is spaced by syllable, and none where the syllables
/// run together or carry no mark.
#[test]
fn a_marked_reading_is_toned_where_its_syllables_can_be_told() {
    let theme = Theme::default();
    let colours = |reading| -> Vec<Style> {
        toned(reading, Tones::Coloured, &theme)
            .into_iter()
            .filter(|span| span.content != " ")
            .map(|span| span.style)
            .collect()
    };
    assert_eq!(colours("qī bǎo"), [theme.tones[0], theme.tones[2]]);
    assert_eq!(colours("hǎo"), [theme.tones[2]]);
    assert_eq!(colours("bōrě"), [theme.heading]);
    assert_eq!(colours("古岳切 見二江入"), [theme.heading, theme.heading]);
}

/// A heading wider than the card is cut, saying so, and still ends in
/// the speaker.
#[test]
fn a_heading_too_wide_is_cut() {
    let dictionary = dictionary();
    let line = heading(
        &head("好", false, false),
        &found(&dictionary, "好"),
        0,
        10,
        &Theme::default(),
    );
    let said = line.to_string();
    assert!(said.contains('…'), "{said}");
    assert!(said.ends_with("🔊"), "{said}");
    assert!(display_width(&said) <= 10, "{said}");
}

/// The switcher names the dictionary shown, where it stands among those
/// holding the word, and the arrows either side, each part's columns
/// kept; one dictionary is named alone.
#[test]
fn the_switcher_names_the_dictionary_shown_between_its_arrows() {
    let theme = Theme::default();
    let found = ["CC-CEDICT", "國語辭典簡編本", "康熙字典"].map(|dictionary| Found {
        dictionary,
        is_as_written: false,
        entries: Vec::new(),
    });
    let foot = switcher(&found, 1, &theme).expect("a switcher");
    let said = foot.line.to_string();
    assert_eq!(said, " ‹ 國語辭典簡編本  2/3 › ");
    let at = |range: &Range<u16>| {
        let start = usize::from(range.start);
        said.chars()
            .scan(0u16, |cells, glyph| {
                let at = *cells;
                *cells += display_width(&glyph.to_string());
                Some((at, glyph))
            })
            .find(|(at, _)| usize::from(*at) == start)
            .map(|(_, glyph)| glyph)
    };
    assert_eq!(
        at(foot.places.back.as_ref().expect("a back arrow")),
        Some('‹')
    );
    assert_eq!(at(&foot.places.name), Some('國'));
    assert_eq!(at(foot.places.on.as_ref().expect("an on arrow")), Some('›'));

    let alone = switcher(&found[..1], 0, &theme).expect("a switcher");
    assert_eq!(alone.line.to_string(), " CC-CEDICT ");
    assert!(alone.places.back.is_none() && alone.places.on.is_none());
    assert!(switcher(&[], 0, &theme).is_none());
}

/// A long name is cut in the switcher, saying so.
#[test]
fn a_long_name_is_cut_in_the_switcher() {
    let found = [Found {
        dictionary: "A Dictionary With A Very Long Name",
        is_as_written: false,
        entries: Vec::new(),
    }];
    let said = switcher(&found, 0, &Theme::default())
        .expect("a switcher")
        .line
        .to_string();
    assert!(said.contains('…'), "{said}");
}

/// An indented line is set in by its indent on every line it wraps to,
/// and wrapped to the width the indent leaves.
#[test]
fn an_indented_line_keeps_its_indent_as_it_wraps() {
    let plain = Style::default();
    let lines = indented("  ", &[(plain, "very good indeed".to_owned())], 8, plain);
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    assert_eq!(text, ["  very", "  good", "  indeed"]);
    let flush = indented("", &[(plain, "very good".to_owned())], 8, plain);
    assert_eq!(flush[0].to_string(), "very");
}

/// A sense number hangs in its own style, and the lines its sense wraps
/// to are set in under the sense's text, not under the number.
#[test]
fn a_sense_number_hangs_before_its_wrapped_text() {
    let accent = Style::default().add_modifier(Modifier::BOLD);
    let runs = [(
        Style::default(),
        "1. good; well; proper; easy to".to_owned(),
    )];
    let lines = indented("", &runs, 16, accent);
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    assert_eq!(text, ["1. good; well;", "   proper; easy", "   to"]);
    assert_eq!(lines[0].spans[0].content, "1.");
    assert_eq!(lines[0].spans[0].style, accent);
}

/// Each way a dictionary numbers its senses is found, and a decimal or a
/// number in running text is not one.
#[test]
fn a_sense_number_is_found_in_each_of_its_forms() {
    for (text, number) in [
        ("1. to read aloud", Some("1.")),
        ("12.稱讚", Some("12.")),
        ("2、喜愛", Some("2、")),
        ("(3) an example", Some("(3)")),
        ("（4）例", Some("（4）")),
        ("⑤ 用法", Some("⑤")),
        ("1.5 km of road", None),
        ("2015 Kroll", None),
        ("good; well", None),
    ] {
        assert_eq!(sense_number(text).map(|cut| &text[..cut]), number, "{text}");
    }
}

#[test]
fn a_wrapped_line_keeps_each_run_in_its_own_style() {
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let lines = wrap_styled(
        &[
            (bold, "1".to_owned()),
            (Style::default(), " very good indeed".to_owned()),
        ],
        8,
    );
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    assert_eq!(text, ["1 very", "good", "indeed"]);
    assert_eq!(lines[0].spans[0].style, bold);
    assert_eq!(lines[0].spans[0].content, "1");
    assert!(
        lines[1..]
            .iter()
            .all(|line| line.spans.iter().all(|span| span.style != bold))
    );
}

/// A dictionary of Hakka and Tâi-lô, whose readings are not pinyin.
fn as_written() -> Dictionary {
    let entries = [
        ("食", "siid5", "sense"),
        ("食", "【白】tsia̍h", "sense"),
        ("間房", "gien24 fong11", "sense"),
    ];
    built(&entries, true)
}

/// A reading that is not pinyin is drawn as it is written, in the
/// heading's colour, whether or not the page's tones are on: no digit is
/// taken for a tone, and no mark for a Mandarin one.
#[test]
fn a_reading_that_is_not_pinyin_is_drawn_as_written() {
    let dictionary = as_written();
    let theme = Theme::default();
    for is_toned in [true, false] {
        let room = found(&dictionary, "間房");
        let line = heading(&head("間房", false, is_toned), &room, 0, 40, &theme);
        assert!(
            line.to_string().starts_with("間房  gien24 fong11"),
            "{line}"
        );
        let styles: Vec<Style> = line.spans.iter().map(|span| span.style).collect();
        assert!(theme.tones.iter().all(|tone| !styles.contains(tone)));

        let eat = found(&dictionary, "食");
        let drawn = body(&eat, 0, (&head("食", false, is_toned), 40), &theme);
        let headings: Vec<String> = drawn.iter().map(ToString::to_string).collect();
        assert!(headings.contains(&"siid5".to_owned()), "{headings:?}");
        assert!(headings.contains(&"【白】tsia̍h".to_owned()), "{headings:?}");
        let styles = drawn.iter().flat_map(|line| &line.spans);
        assert!(
            styles
                .into_iter()
                .all(|span| !theme.tones.contains(&span.style))
        );
    }
}
