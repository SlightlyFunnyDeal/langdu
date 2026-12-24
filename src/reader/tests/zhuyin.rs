//! The zhuyin made of a reading, beside the zhuyin the ministry's own
//! dictionaries print with it.

use std::path::Path;

use crate::dictionary::{Dictionary, Named};
use crate::reader::{is_zhuyin, syllables_in, zhuyin};

/// `reading` in zhuyin, its spaces left out.
fn written(reading: &str, word: &str) -> Option<String> {
    let syllables = syllables_in(reading, word)?;
    let zhuyin = |part: &&str| zhuyin(part).unwrap_or_else(|| (*part).to_owned());
    Some(syllables.iter().map(zhuyin).collect())
}

/// The ministry's releases, as `langdu fetch` leaves them in `data/moe/`:
/// each entry's pinyin gives the zhuyin printed under it. The few that do
/// not are the ministry's own slips, a pinyin short of a syllable or of a
/// tone, or none, and 誒, whose ề is no vowel read here.
#[test]
#[ignore = "needs the ministry's dictionaries fetched"]
fn the_ministrys_pinyin_gives_its_zhuyin() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/moe");
    for (name, fewest, slips) in [
        ("dict_concised_2014_20260929.zip", 45_000, 24),
        ("dict_revised_2015_20260929.zip", 162_000, 8),
    ] {
        let bytes = std::fs::read(dir.join(name)).expect("fetched");
        let file = Named {
            name,
            bytes: &bytes,
        };
        let dictionary = Dictionary::import(&[file], None)
            .expect("it imports")
            .dictionary;
        let mut compared = 0;
        let mut differ = Vec::new();
        for entry in dictionary.entries() {
            let printed = entry.lines().next().map(|line| line.text());
            let printed = printed.filter(|line| is_zhuyin(line));
            let (Some(printed), Some(reading)) = (printed, entry.reading()) else {
                continue;
            };
            let word = entry.headwords().next().unwrap_or_default();
            let printed: String = printed.split_whitespace().collect();
            compared += 1;
            if written(reading, word).as_ref() != Some(&printed) {
                differ.push((word, reading, printed));
            }
        }
        assert!(compared > fewest, "{name}: only {compared} compared");
        assert_eq!(differ.len(), slips, "{name}: {differ:?}");
    }
}
