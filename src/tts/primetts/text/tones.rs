//! What the lexicon does not say: the tone 一 and 不 take from the
//! syllable after them.
//!
//! The lexicon's phrases are an input method's, which spells a 一 that
//! opens one in its own tone and a 不 that ends one in the rising tone,
//! whatever follows, so both are settled here as one read alone is.

use super::Sound;
use crate::tts::text::is_in_a_number;

/// What 一 and 不 change before, and what they change to.
const FALLING: u32 = 4;
const RISING: u32 = 2;

/// The tone 一 has of its own.
const LEVEL: u32 = 1;

/// The numerals that are digits or the decimal point, before which 一 is
/// one of a row of digits.
const DIGITS: &str = "零〇一二三四五六七八九十點\u{70b9}";

const ORDINAL: char = '第';

/// What 一 goes before as the first of a series rather than as a count,
/// keeping its own tone: 一月, 一樓, 一流. These are the phrases g2pW reads
/// so of the 473 the lexicon holds that open with 一, and their Simplified
/// forms, for a word the card hands over as its book spells it.
const FIRST_OF: &str = "月號樓流級壘階旬哥号楼级垒阶";

/// One syllable of what is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Syllable<'a> {
    /// The character it is the reading of.
    pub(super) character: char,
    pub(super) zhuyin: &'a str,
    pub(super) tone: u32,
    /// Whether the character opens what it was read in, a phrase or
    /// itself alone, and whether it ends it.
    is_first: bool,
    is_last: bool,
}

/// Where in the phrase it was read in a character stands.
#[derive(Debug, Clone, Copy)]
pub(super) struct Within {
    pub(super) is_first: bool,
    pub(super) is_last: bool,
}

impl Within {
    /// A character read alone.
    pub(super) const ALONE: Self = Self {
        is_first: true,
        is_last: true,
    };
}

impl<'a> Syllable<'a> {
    /// A reading as the lexicon writes one: zhuyin, then its tone.
    pub(super) fn of(character: char, reading: &'a str, within: Within) -> Self {
        let zhuyin = reading.trim_end_matches(|tone: char| tone.is_ascii_digit());
        Self {
            character,
            zhuyin,
            tone: reading[zhuyin.len()..].parse().unwrap_or(0),
            is_first: within.is_first,
            is_last: within.is_last,
        }
    }
}

/// Gives every 一 that opens what it was read in, and every 不 that ends
/// it, the tone it takes from what follows it.
pub(super) fn settle(sounds: &mut [(usize, Sound<'_>)]) {
    for at in 0..sounds.len() {
        let Some(here) = syllable_at(sounds, Some(at)) else {
            continue;
        };
        let before = syllable_at(sounds, at.checked_sub(1));
        let after = syllable_at(sounds, Some(at + 1));
        let Some(tone) = changed(here, before, after) else {
            continue;
        };
        if let (_, Sound::Syllable(said)) = &mut sounds[at] {
            said.tone = tone;
        }
    }
}

fn syllable_at<'a>(sounds: &[(usize, Sound<'a>)], at: Option<usize>) -> Option<Syllable<'a>> {
    match sounds.get(at?) {
        Some((_, Sound::Syllable(said))) => Some(*said),
        _ => None,
    }
}

/// The tone `here` takes between the syllables either side of it, if it
/// is not the one it has.
fn changed(
    here: Syllable<'_>,
    before: Option<Syllable<'_>>,
    after: Option<Syllable<'_>>,
) -> Option<u32> {
    let after_tone = after.map(|after| after.tone);
    match (here.character, here.tone) {
        ('不', FALLING | RISING) if here.is_last => {
            let tone = if after_tone == Some(FALLING) {
                RISING
            } else {
                FALLING
            };
            (tone != here.tone).then_some(tone)
        }
        ('一', LEVEL) if here.is_first => {
            let character = |said: Syllable<'_>| said.character;
            let is_counted = is_counted(before.map(character), after.map(character));
            match after_tone {
                _ if is_counted => None,
                Some(FALLING) => Some(RISING),
                Some(1..=3) => Some(FALLING),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a 一 between `before` and `after` is a numeral counted rather
/// than said with sandhi: 十一, 第一, 一九四九, or the first of a series, as
/// 一月.
fn is_counted(before: Option<char>, after: Option<char>) -> bool {
    before.is_some_and(|said| said == ORDINAL || is_in_a_number(said))
        || after.is_some_and(|said| DIGITS.contains(said) || FIRST_OF.contains(said))
}
