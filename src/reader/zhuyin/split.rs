//! Telling a reading's syllables apart, where the dictionary runs them
//! together.

use super::{is_letter, zhuyin};
use crate::reader::pinyin::{marked_tone, syllable_tone, toneless};

/// The most letters a syllable is spelled with, its number among them:
/// `zhuang1`.
const LONGEST: usize = 7;

/// What joins the syllables of a word where it is written as one.
const JOINTS: [char; 3] = ['-', '\'', '’'];

/// The syllables of `word`'s `reading`, each of which [`zhuyin()`] writes,
/// and among them any mark that stands alone, such as the comma of a
/// proverb.
///
/// Where the reading is not spaced by the syllable it is split into one for
/// each character of the word, never across a space, a hyphen or an
/// apostrophe; an `r` that ends a run is 兒's.
///
/// `None` where it is not pinyin, or splits more ways than one: `jīngāng` is
/// `jīn gāng` or `jīng āng`.
#[must_use]
pub fn syllables_in<'a>(reading: &'a str, word: &str) -> Option<Vec<&'a str>> {
    let spaced: Vec<&str> = reading.split_whitespace().collect();
    let is_spaced = (spaced.iter()).all(|part| !part.contains(is_letter) || zhuyin(part).is_some());
    let syllables = if is_spaced {
        spaced
    } else {
        split(
            reading,
            word.chars().filter(|&letter| is_letter(letter)).count(),
        )?
    };
    is_toned(&syllables).then_some(syllables)
}

/// Whether `syllables` carry tones as pinyin does. One numbered, they all
/// are, and a letter among them that is not is Latin: `e ren2`. A lone one
/// may be neutral, but not each of several.
fn is_toned(syllables: &[&str]) -> bool {
    let read = || (syllables.iter()).filter(|syllable| syllable.contains(is_letter));
    if read().any(|syllable| syllable_tone(syllable).is_some()) {
        return read().all(|syllable| syllable_tone(syllable).is_some());
    }
    read().count() == 1 || read().any(|syllable| marked_tone(syllable).is_some())
}

/// The ways a reading splits, from one place in it to its end, into a given
/// number of syllables.
#[derive(Debug, Clone, Copy)]
enum Ways {
    None,
    /// One, whose first syllable ends here.
    One(usize),
    Several,
}

/// `reading` split into `count` syllables, where it splits one way.
fn split(reading: &str, count: usize) -> Option<Vec<&str>> {
    // By the byte a syllable starts at, then by how many are left.
    let mut ways = vec![Vec::new(); reading.len() + 1];
    ways[reading.len()] = vec![Ways::None; count + 1];
    ways[reading.len()][0] = Ways::One(reading.len());
    for (at, letter) in reading.char_indices().rev() {
        ways[at] = if is_letter(letter) {
            ways_through(&syllable_ends(reading, at), &ways, count)
        } else {
            ways[at + letter.len_utf8()].clone()
        };
    }

    let mut syllables = Vec::with_capacity(count);
    let (mut at, mut left) = (0, count);
    while let Some(letter) = reading[at..].chars().next() {
        let mut end = at + letter.len_utf8();
        if is_letter(letter) {
            let Ways::One(first) = ways[at][left] else {
                return None;
            };
            end = first;
            left -= 1;
        }
        if !letter.is_whitespace() && !JOINTS.contains(&letter) {
            syllables.push(&reading[at..end]);
        }
        at = end;
    }
    Some(syllables)
}

/// The ways on from a place whose next syllable may end at any of `ends`, by
/// how many syllables are left there.
fn ways_through(ends: &[usize], ways: &[Vec<Ways>], count: usize) -> Vec<Ways> {
    let mut through = vec![Ways::None; count + 1];
    for &end in ends {
        for left in 1..=count {
            through[left] = match (through[left], ways[end][left - 1]) {
                (found, Ways::None) => found,
                (Ways::None, Ways::One(_)) => Ways::One(end),
                _ => Ways::Several,
            };
        }
    }
    through
}

/// Where a syllable that starts at `at` in `reading` may end: before a
/// vowel only where it could go no further, so that `jiā` is not `ji ā`.
fn syllable_ends(reading: &str, at: usize) -> Vec<usize> {
    let rest = &reading[at..];
    let run = (rest.split(|letter| !is_letter(letter)).next()).unwrap_or(rest);
    let mut ends: Vec<usize> = (run.char_indices().take(LONGEST))
        .map(|(from, letter)| from + letter.len_utf8())
        .filter(|&end| {
            let part = &run[..end];
            // An r before another syllable is that one's initial.
            let is_whole = !part.ends_with('r') || run == "r" || toneless(part) == "er";
            is_whole && zhuyin(part).is_some()
        })
        .collect();
    let last = ends.last().copied();
    ends.retain(|&end| Some(end) == last || !toneless(&run[end..]).starts_with(['a', 'o', 'e']));
    ends.iter().map(|end| at + end).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spaced by the syllable, a reading is taken as it stands, its marks
    /// kept; one syllable may be neutral, and a word may be read in more
    /// syllables or fewer than it has characters.
    #[test]
    fn a_spaced_reading_is_taken_as_it_stands() {
        for (reading, word, syllables) in [
            ("lang3 du2", "朗讀", vec!["lang3", "du2"]),
            ("nǎo róng", "腦容量", vec!["nǎo", "róng"]),
            ("gèr", "個兒", vec!["gèr"]),
            ("de", "的", vec!["de"]),
            ("yi1 , er4", "一，二", vec!["yi1", ",", "er4"]),
        ] {
            assert_eq!(syllables_in(reading, word), Some(syllables), "{reading}");
        }
    }

    #[test]
    fn a_reading_run_together_is_split_where_it_splits_one_way() {
        for (reading, word, syllables) in [
            ("cíjì", "慈濟", vec!["cí", "jì"]),
            (
                "cíjì gōngdé huì",
                "慈濟功德會",
                vec!["cí", "jì", "gōng", "dé", "huì"],
            ),
            ("xiǎoháir", "小孩兒", vec!["xiǎo", "hái", "r"]),
            ("xīān", "西安", vec!["xī", "ān"]),
            ("xīngqīèr", "星期二", vec!["xīng", "qī", "èr"]),
            ("nǚ'ér", "女兒", vec!["nǚ", "ér"]),
            ("yīn'àn", "陰暗", vec!["yīn", "àn"]),
            ("yīzhāo-yīxī", "一朝一夕", vec!["yī", "zhāo", "yī", "xī"]),
            ("héshang", "和尚", vec!["hé", "shang"]),
            (
                "cíjì, cíjì",
                "慈濟，慈濟",
                vec!["cí", "jì", ",", "cí", "jì"],
            ),
        ] {
            assert_eq!(syllables_in(reading, word), Some(syllables), "{reading}");
        }
    }

    /// Two ways to split it, none, or none to the word's own length: no
    /// zhuyin rather than a guess.
    #[test]
    fn a_reading_that_does_not_split_one_way_gives_none() {
        for (reading, word) in [
            ("jīngāng", "金剛"),
            ("yīnàn", "陰暗"),
            ("xīnān", "心安"),
            ("jiāotōng", "交易通"),
            ("shìjiāmóuní", "釋迦牟尼佛"),
            ("iàzhí", "價值"),
            ("wu\u{30c}dǎo", "舞蹈"),
        ] {
            assert_eq!(syllables_in(reading, word), None, "{reading}");
        }
    }

    /// Latin among numbered syllables is not a neutral one, and neither is
    /// every syllable of a reading that marks no tone.
    #[test]
    fn letters_beside_a_reading_are_not_read_as_pinyin() {
        for (reading, word) in [
            ("e ren2", "e人"),
            ("A pian4", "A片"),
            ("ka3 la1 O K", "卡拉OK"),
            ("ma ma", "媽媽"),
            ("古岳切 見二江入", "覺"),
        ] {
            assert_eq!(syllables_in(reading, word), None, "{reading}");
        }
    }
}
