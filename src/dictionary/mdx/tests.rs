//! The importer against `.mdx` files built here, entry by entry.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::*;
use crate::dictionary::entry::RunKind;
use crate::dictionary::index::Dictionary;

/// How the file under test is built.
struct Shape<'a> {
    header: &'a str,
    is_wide: bool,
    block_type: u8,
    keys_per_block: usize,
}

const PLAIN: &str =
    r#"GeneratedByEngineVersion="2.0" Encrypted="2" Encoding="UTF-8" Format="Html" Title="小辭典""#;

fn zlib(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("it compresses");
    encoder.finish().expect("it compresses")
}

fn compressed(kind: u8, bytes: &[u8]) -> Vec<u8> {
    let body = if kind == 0 {
        bytes.to_vec()
    } else {
        zlib(bytes)
    };
    [&[kind, 0, 0, 0][..], &[0; 4], &body].concat()
}

fn text(value: &str, is_wide: bool) -> Vec<u8> {
    if is_wide {
        value.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        value.as_bytes().to_vec()
    }
}

/// An `.mdx` of `entries`, each a headword and its record.
fn built(shape: &Shape<'_>, entries: &[(&str, &str)]) -> Vec<u8> {
    let terminator: &[u8] = if shape.is_wide { &[0, 0] } else { &[0] };
    let mut records = Vec::new();
    let mut keyed = Vec::new();
    for (key, record) in entries {
        let mut entry = (records.len() as u64).to_be_bytes().to_vec();
        entry.extend(text(key, shape.is_wide));
        entry.extend_from_slice(terminator);
        keyed.push(entry);
        records.extend(text(&format!("{record}\r\n"), shape.is_wide));
        records.extend_from_slice(terminator);
    }
    let blocks: Vec<Vec<u8>> = keyed
        .chunks(shape.keys_per_block)
        .map(|chunk| compressed(shape.block_type, &chunk.concat()))
        .collect();
    let key_blocks = blocks.concat();
    let scrambled = vec![0xA5; 24];

    let header: Vec<u8> = format!("<Dictionary {} />\0", shape.header)
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut file = (header.len() as u32).to_be_bytes().to_vec();
    file.extend(header);
    file.extend([0; 4]);
    for number in [
        blocks.len(),
        entries.len(),
        0,
        scrambled.len(),
        key_blocks.len(),
    ] {
        file.extend((number as u64).to_be_bytes());
    }
    file.extend([0; 4]);
    file.extend(scrambled);
    file.extend(key_blocks);

    let record_block = compressed(shape.block_type, &records);
    for number in [1, entries.len(), 16, record_block.len()] {
        file.extend((number as u64).to_be_bytes());
    }
    file.extend((record_block.len() as u64).to_be_bytes());
    file.extend((records.len() as u64).to_be_bytes());
    file.extend(record_block);
    file
}

fn imported(shape: &Shape<'_>, entries: &[(&str, &str)]) -> Result<Imported, Error> {
    let bytes = built(shape, entries);
    Dictionary::import(
        &[Named {
            name: "small.mdx",
            bytes: &bytes,
        }],
        None,
    )
}

const ENTRIES: &[(&str, &str)] = &[
    (
        "朗讀",
        "<div>高聲的誦讀詩文。</div><div>參見<a href=\"entry://默讀\">默讀</a></div>",
    ),
    ("朗诵", "@@@LINK=朗讀"),
    ("默讀", "<b>不出聲</b>地讀。"),
];

fn plain() -> Shape<'static> {
    Shape {
        header: PLAIN,
        is_wide: false,
        block_type: 2,
        keys_per_block: 1,
    }
}

fn texts(dictionary: &Dictionary, word: &str) -> Vec<String> {
    dictionary.look_up(word)[0]
        .lines()
        .map(|line| line.text())
        .collect()
}

#[test]
fn keys_walked_across_blocks_find_their_records() {
    let dictionary = imported(&plain(), ENTRIES).expect("it imports").dictionary;
    assert_eq!(dictionary.name(), "小辭典");
    assert_eq!(texts(&dictionary, "朗讀"), ["高聲的誦讀詩文。", "參見默讀"]);
    assert_eq!(texts(&dictionary, "默讀"), ["不出聲地讀。"]);
    let line = dictionary.look_up("朗讀")[0]
        .lines()
        .nth(1)
        .expect("a second line");
    assert_eq!(line.runs[1].kind, RunKind::Reference);
}

#[test]
fn a_link_record_is_another_headword_of_its_target() {
    let dictionary = imported(&plain(), ENTRIES).expect("it imports").dictionary;
    assert_eq!(dictionary.entry_count(), 2);
    assert_eq!(
        dictionary.look_up("朗诵")[0]
            .headwords()
            .collect::<Vec<_>>(),
        ["朗讀", "朗诵"]
    );
}

#[test]
fn a_utf16_file_reads_as_a_utf8_one_does() {
    let shape = Shape {
        header: r#"GeneratedByEngineVersion="2.0" Encrypted="2" Encoding="UTF-16" Title="小辭典""#,
        is_wide: true,
        ..plain()
    };
    let dictionary = imported(&shape, ENTRIES).expect("it imports").dictionary;
    assert_eq!(texts(&dictionary, "默讀"), ["不出聲地讀。"]);
}

#[test]
fn a_compact_record_expands_through_its_style_sheet() {
    let header = r#"GeneratedByEngineVersion="2.0" Encrypted="2" Compact="Yes" Title="小辭典" StyleSheet="1&#10;&lt;div&gt;&#10;&lt;/div&gt;&#10;2&#10;&lt;b&gt;&#10;&lt;/b&gt;""#;
    let shape = Shape { header, ..plain() };
    let dictionary = imported(&shape, &[("好", "`1`美、善。`2`例`1`如：好人。")])
        .expect("it imports")
        .dictionary;
    let lines: Vec<_> = dictionary.look_up("好")[0].lines().collect();
    assert_eq!(
        lines
            .iter()
            .map(crate::dictionary::entry::Line::text)
            .collect::<Vec<_>>(),
        ["美、善。", "例", "如：好人。"]
    );
    assert_eq!(lines[1].runs[0].kind, RunKind::Emphasis);
}

#[test]
fn variants_this_cannot_read_are_refused_with_their_reason() {
    let cases = [
        (
            Shape {
                block_type: 1,
                ..plain()
            },
            "type 1",
        ),
        (
            Shape {
                block_type: 0,
                ..plain()
            },
            "type 0",
        ),
        (
            Shape {
                header: r#"GeneratedByEngineVersion="2.0" Encrypted="1""#,
                ..plain()
            },
            "registration",
        ),
        (
            Shape {
                header: r#"GeneratedByEngineVersion="1.2" Encrypted="0""#,
                ..plain()
            },
            "version 2",
        ),
        (
            Shape {
                header: r#"GeneratedByEngineVersion="2.0" Encoding="GBK""#,
                ..plain()
            },
            "GBK",
        ),
    ];
    for (shape, said) in cases {
        let Err(Error::Unsupported(reason)) = imported(&shape, ENTRIES) else {
            panic!("expected a refusal naming {said}");
        };
        assert!(reason.contains(said), "{reason}");
    }
}

#[test]
fn a_file_cut_short_is_refused() {
    let bytes = built(&plain(), ENTRIES);
    for length in [3, 40, bytes.len() - 5] {
        let file = Named {
            name: "small.mdx",
            bytes: &bytes[..length],
        };
        assert!(Dictionary::import(&[file], None).is_err(), "{length}");
    }
}
