use super::*;
use crate::dictionary::index::Dictionary;

/// A `StarDict` dictionary of `entries`, each its headword and its
/// `sametypesequence` fields, as the files a reader would pick.
struct Built {
    ifo: Vec<u8>,
    idx: Vec<u8>,
    dict: Vec<u8>,
    syn: Vec<u8>,
}

fn built(types: &str, entries: &[(&str, &[&str])], synonyms: &[(&str, u32)]) -> Built {
    let mut idx = Vec::new();
    let mut dict = Vec::new();
    for (headword, fields) in entries {
        let start = dict.len();
        for (at, field) in fields.iter().enumerate() {
            dict.extend_from_slice(field.as_bytes());
            if at + 1 < fields.len() {
                dict.push(0);
            }
        }
        idx.extend_from_slice(headword.as_bytes());
        idx.push(0);
        idx.extend_from_slice(&(start as u32).to_be_bytes());
        idx.extend_from_slice(&((dict.len() - start) as u32).to_be_bytes());
    }
    let mut syn = Vec::new();
    for (word, target) in synonyms {
        syn.extend_from_slice(word.as_bytes());
        syn.push(0);
        syn.extend_from_slice(&target.to_be_bytes());
    }
    let ifo = format!(
        "{MAGIC}\nversion=2.4.2\nwordcount={}\nidxfilesize={}\nbookname=佛學小辭典\nsametypesequence={types}\n",
        entries.len(),
        idx.len()
    );
    Built {
        ifo: ifo.into_bytes(),
        idx,
        dict,
        syn,
    }
}

fn imported(built: &Built) -> Result<Imported, Error> {
    let files = [
        Named {
            name: "buddhist.ifo",
            bytes: &built.ifo,
        },
        Named {
            name: "buddhist.idx",
            bytes: &built.idx,
        },
        Named {
            name: "buddhist.dict",
            bytes: &built.dict,
        },
        Named {
            name: "buddhist.syn",
            bytes: &built.syn,
        },
    ];
    Dictionary::import(&files, None)
}

fn texts(dictionary: &Dictionary, word: &str) -> Vec<String> {
    dictionary.look_up(word)[0]
        .lines()
        .map(|line| line.text())
        .collect()
}

/// The dictionary `built` makes, its `.ifo` given `fields` as well.
fn credited(fields: &str) -> Option<String> {
    let mut built = built("m", &[("三昧", &["正定。"])], &[]);
    built.ifo.extend_from_slice(fields.as_bytes());
    imported(&built).expect("it imports").dictionary.credit
}

#[test]
fn a_dictionary_is_credited_to_its_author_and_website() {
    let credit = credited("author=Simon Wiles\nemail=a@b\nwebsite=http://glossaries.dila.edu.tw\n");
    assert_eq!(
        credit.as_deref(),
        Some("Simon Wiles; http://glossaries.dila.edu.tw")
    );
    let empty_author = credited("author=\nwebsite=http://example.org\n");
    assert_eq!(empty_author.as_deref(), Some("http://example.org"));
}

#[test]
fn a_dictionary_with_neither_is_credited_to_its_descriptions_first_sentence() {
    let credit = credited(
        "author=\nwebsite=\ndescription=<br>StarDict/GoldenDict version created by Simon Wiles. More here.\n",
    );
    assert_eq!(
        credit.as_deref(),
        Some("StarDict/GoldenDict version created by Simon Wiles.")
    );
    let escaped = credited("description=Hodous &amp; Soothill. More.\n");
    assert_eq!(escaped.as_deref(), Some("Hodous & Soothill."));
    let chinese = credited("description=丁福保編。共三萬條。\n");
    assert_eq!(chinese.as_deref(), Some("丁福保編。"));
}

#[test]
fn a_dictionary_that_says_nothing_of_either_is_not_credited() {
    assert_eq!(credited(""), None);
    assert_eq!(credited("description=<br><br>\n"), None);
}

#[test]
fn plain_text_entries_keep_their_lines() {
    let built = built(
        "m",
        &[(
            "三昧",
            &["\u{3000}(一)梵語之音譯。\n\u{3000}(二)全稱三不善根。"],
        )],
        &[],
    );
    let dictionary = imported(&built).expect("it imports").dictionary;
    assert_eq!(dictionary.name(), "佛學小辭典");
    assert_eq!(
        texts(&dictionary, "三昧"),
        ["(一)梵語之音譯。", "(二)全稱三不善根。"]
    );
}

#[test]
fn a_reading_field_and_an_html_field_make_one_entry() {
    let built = built(
        "th",
        &[(
            "涅槃",
            &[
                "niè pán",
                "<b>寂滅</b><br>參見<a href=\"entry://滅度\">滅度</a>",
            ],
        )],
        &[],
    );
    let dictionary = imported(&built).expect("it imports").dictionary;
    let entry = dictionary.look_up("涅槃")[0];
    assert_eq!(entry.reading(), Some("niè pán"));
    let lines: Vec<_> = entry.lines().collect();
    assert_eq!(lines[0].runs[0].kind, RunKind::Emphasis);
    assert_eq!(lines[1].runs[1].kind, RunKind::Reference);
}

/// A Pango entry's lines are its newlines, blank ones dropped, and a span
/// open across one stays open.
#[test]
fn a_pango_entry_keeps_its_lines_and_its_emphasis() {
    let built = built(
        "g",
        &[(
            "戒經",
            &["<span weight=\"bold\">亦名：\n律經</span>\n\n戒本疏云。"],
        )],
        &[],
    );
    let dictionary = imported(&built).expect("it imports").dictionary;
    assert_eq!(texts(&dictionary, "戒經"), ["亦名：", "律經", "戒本疏云。"]);
    let kinds: Vec<_> = dictionary.look_up("戒經")[0]
        .lines()
        .map(|line| line.runs[0].kind)
        .collect();
    assert_eq!(
        kinds,
        [RunKind::Emphasis, RunKind::Emphasis, RunKind::Plain]
    );
}

/// The shape of 正法華經詞典's entries: each citation under the witness it
/// is from.
#[test]
fn tabbed_lines_in_xdxf_are_set_in() {
    let built = built(
        "x",
        &[(
            "加勸",
            &["<b>加勸</b> (jiā quàn)\n見<kref k=\"勸\">勸</kref>\t\n\tK.19.3.\tAnantamati\n"],
        )],
        &[],
    );
    let dictionary = imported(&built).expect("it imports").dictionary;
    let lines: Vec<_> = dictionary.look_up("加勸")[0].lines().collect();
    let read: Vec<_> = lines
        .iter()
        .map(|line| (line.indent, line.text()))
        .collect();
    assert_eq!(
        read,
        [
            (0, "加勸 (jiā quàn)".to_owned()),
            (0, "見勸".to_owned()),
            (1, "K.19.3. Anantamati".to_owned()),
        ]
    );
    assert_eq!(lines[1].runs[1].kind, RunKind::Reference);
}

#[test]
fn newlines_in_html_are_spaces() {
    let built = built("h", &[("佛", &["覺者。\n\t一切智。"])], &[]);
    let dictionary = imported(&built).expect("it imports").dictionary;
    assert_eq!(texts(&dictionary, "佛"), ["覺者。 一切智。"]);
}

#[test]
fn a_synonym_is_another_headword_of_its_entry() {
    let built = built(
        "m",
        &[("佛陀", &["覺者。"]), ("菩薩", &["覺有情。"])],
        &[("浮屠", 0)],
    );
    let dictionary = imported(&built).expect("it imports").dictionary;
    assert_eq!(texts(&dictionary, "浮屠"), ["覺者。"]);
    assert_eq!(
        dictionary.look_up("浮屠")[0]
            .headwords()
            .collect::<Vec<_>>(),
        ["佛陀", "浮屠"]
    );
}

#[test]
fn entries_with_no_sametypesequence_lead_each_field_with_its_type() {
    let mut built = built("m", &[], &[]);
    built.ifo = format!("{MAGIC}\nbookname=無序\n").into_bytes();
    let record = b"tqi\0mdry\0";
    built.dict = record.to_vec();
    built.idx = [
        &"乾"
            .as_bytes()
            .iter()
            .copied()
            .chain([0])
            .collect::<Vec<u8>>()[..],
        &0_u32.to_be_bytes(),
        &(record.len() as u32).to_be_bytes(),
    ]
    .concat();
    let dictionary = imported(&built).expect("it imports").dictionary;
    let entry = dictionary.look_up("乾")[0];
    assert_eq!(entry.reading(), Some("qi"));
    assert_eq!(
        entry.lines().map(|line| line.text()).collect::<Vec<_>>(),
        ["dry"]
    );
}

#[test]
fn a_dictionary_of_no_readable_type_is_refused() {
    let built = built("W", &[("聲", &["RIFF"])], &[]);
    let Err(Error::Unsupported(reason)) = imported(&built) else {
        panic!("expected a refusal");
    };
    assert!(reason.contains('W'), "{reason}");
}

#[test]
fn a_missing_dict_file_is_named() {
    let built = built("m", &[("佛", &["覺者"])], &[]);
    let files = [
        Named {
            name: "buddhist.ifo",
            bytes: &built.ifo,
        },
        Named {
            name: "buddhist.idx",
            bytes: &built.idx,
        },
    ];
    let Err(Error::Unreadable(reason)) = Dictionary::import(&files, None) else {
        panic!("expected a refusal");
    };
    assert!(reason.contains(".dict"), "{reason}");
}

#[test]
fn an_index_cut_short_is_refused() {
    let mut built = built("m", &[("佛", &["覺者"])], &[]);
    built.idx.truncate(built.idx.len() - 2);
    assert!(matches!(imported(&built), Err(Error::Unreadable(_))));
}

#[test]
fn a_stardict_part_goes_with_the_rest_of_its_set_alone() {
    assert!(is_companion("佛學.idx", "佛學.IFO"));
    assert!(is_companion("佛學.ifo", "佛學.dict.dz"));
    assert!(!is_companion("佛學.ifo", "其他.idx"));
    assert!(!is_companion("佛學.ifo", "佛學.txt"));
    assert!(!is_companion("abc.dsl", "abc.dsl"));
    assert!(crate::dictionary::is_dictionary_file("佛學.ifo"));
    assert!(!crate::dictionary::is_dictionary_file("佛學.idx"));
}
