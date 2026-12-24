//! Turning pinyin into zhuyin, set down as the Ministry of Education's
//! dictionaries set it.

mod split;

use crate::reader::pinyin::{tone_of, toneless};

pub use split::syllables_in;

/// Pinyin's initials, those of two letters before the ones they begin with.
const INITIALS: [(&str, char); 21] = [
    ("zh", 'ㄓ'),
    ("ch", 'ㄔ'),
    ("sh", 'ㄕ'),
    ("b", 'ㄅ'),
    ("p", 'ㄆ'),
    ("m", 'ㄇ'),
    ("f", 'ㄈ'),
    ("d", 'ㄉ'),
    ("t", 'ㄊ'),
    ("n", 'ㄋ'),
    ("l", 'ㄌ'),
    ("g", 'ㄍ'),
    ("k", 'ㄎ'),
    ("h", 'ㄏ'),
    ("j", 'ㄐ'),
    ("q", 'ㄑ'),
    ("x", 'ㄒ'),
    ("r", 'ㄖ'),
    ("z", 'ㄗ'),
    ("c", 'ㄘ'),
    ("s", 'ㄙ'),
];

/// The initials whose `i` is no sound of its own, and so is not written.
const EMPTY_RIMED: &str = "ㄓㄔㄕㄖㄗㄘㄙ";

/// The initials after which pinyin writes ü as `u`.
const FRONTED: &str = "ㄐㄑㄒ";

/// The finals that stand alone as they do after an initial.
const BARE_FINALS: [(&str, &str); 11] = [
    ("a", "ㄚ"),
    ("o", "ㄛ"),
    ("e", "ㄜ"),
    ("ai", "ㄞ"),
    ("ei", "ㄟ"),
    ("ao", "ㄠ"),
    ("ou", "ㄡ"),
    ("an", "ㄢ"),
    ("en", "ㄣ"),
    ("ang", "ㄤ"),
    ("eng", "ㄥ"),
];

/// The finals found only after an initial.
const FINALS: [(&str, &str); 23] = [
    ("i", "ㄧ"),
    ("ia", "ㄧㄚ"),
    ("ie", "ㄧㄝ"),
    ("iao", "ㄧㄠ"),
    ("iu", "ㄧㄡ"),
    ("ian", "ㄧㄢ"),
    ("in", "ㄧㄣ"),
    ("iang", "ㄧㄤ"),
    ("ing", "ㄧㄥ"),
    ("iong", "ㄩㄥ"),
    ("u", "ㄨ"),
    ("ua", "ㄨㄚ"),
    ("uo", "ㄨㄛ"),
    ("uai", "ㄨㄞ"),
    ("ui", "ㄨㄟ"),
    ("uan", "ㄨㄢ"),
    ("un", "ㄨㄣ"),
    ("uang", "ㄨㄤ"),
    ("ong", "ㄨㄥ"),
    ("ü", "ㄩ"),
    ("üe", "ㄩㄝ"),
    ("üan", "ㄩㄢ"),
    ("ün", "ㄩㄣ"),
];

/// The syllables with no initial that are spelled otherwise than their
/// final is after one.
const WHOLE: [(&str, &str); 26] = [
    ("er", "ㄦ"),
    ("yi", "ㄧ"),
    ("ya", "ㄧㄚ"),
    ("yo", "ㄧㄛ"),
    ("ye", "ㄧㄝ"),
    ("yai", "ㄧㄞ"),
    ("yao", "ㄧㄠ"),
    ("you", "ㄧㄡ"),
    ("yan", "ㄧㄢ"),
    ("yin", "ㄧㄣ"),
    ("yang", "ㄧㄤ"),
    ("ying", "ㄧㄥ"),
    ("yong", "ㄩㄥ"),
    ("yu", "ㄩ"),
    ("yue", "ㄩㄝ"),
    ("yuan", "ㄩㄢ"),
    ("yun", "ㄩㄣ"),
    ("wu", "ㄨ"),
    ("wa", "ㄨㄚ"),
    ("wo", "ㄨㄛ"),
    ("wai", "ㄨㄞ"),
    ("wei", "ㄨㄟ"),
    ("wan", "ㄨㄢ"),
    ("wen", "ㄨㄣ"),
    ("wang", "ㄨㄤ"),
    ("weng", "ㄨㄥ"),
];

/// What the first to fourth tones are marked with, after the syllable.
const TONES: [&str; 4] = ["", "ˊ", "ˇ", "ˋ"];

/// What the neutral tone is marked with, before the syllable.
const NEUTRAL: char = '˙';

/// 兒化, after the syllable and its tone.
const RETROFLEX: &str = "ㄦ";

/// `syllable`'s zhuyin, from pinyin whose tone is a number or a mark:
/// `lang3` and `lǎng` both give `ㄌㄤˇ`. The neutral tone is marked before
/// the syllable, `˙ㄇㄚ`, and an `r` the syllable ends in is written after
/// its tone, `ㄍㄜˋㄦ` for `gèr`.
///
/// `None` for what is not one syllable of pinyin, such as a 反切, a Latin
/// capital or two syllables run together.
#[must_use]
pub fn zhuyin(syllable: &str) -> Option<String> {
    let tone = tone_of(syllable);
    let letters = toneless(syllable);
    // Without a tone it is neutral only as plain letters: a capital is Latin,
    // and marks that tell no one tone are of several syllables.
    if tone.is_none() && letters != syllable {
        return None;
    }
    let (body, ending) = match letters.strip_suffix('r') {
        Some("") => return Some(RETROFLEX.to_owned()),
        Some(body) if body != "e" => (body, RETROFLEX),
        _ => (letters.as_str(), ""),
    };
    let sound = sound(body)?;
    Some(match tone {
        Some(tone @ 1..=4) => format!("{sound}{}{ending}", TONES[usize::from(tone - 1)]),
        _ => format!("{NEUTRAL}{sound}{ending}"),
    })
}

/// The zhuyin of a syllable's letters, without its tone.
fn sound(letters: &str) -> Option<String> {
    let of = |finals: &[(&str, &'static str)], spelled: &str| {
        (finals.iter()).find_map(|&(pinyin, zhuyin)| (pinyin == spelled).then_some(zhuyin))
    };
    if let Some(whole) = of(&WHOLE, letters).or_else(|| of(&BARE_FINALS, letters)) {
        return Some(whole.to_owned());
    }
    let (initial, rime) = (INITIALS.iter())
        .find_map(|&(pinyin, zhuyin)| Some((zhuyin, letters.strip_prefix(pinyin)?)))?;
    if rime == "i" && EMPTY_RIMED.contains(initial) {
        return Some(initial.to_string());
    }
    let rime = match rime.strip_prefix('u') {
        Some(rest) if FRONTED.contains(initial) => format!("ü{rest}"),
        _ => rime.to_owned(),
    };
    let rime = of(&BARE_FINALS, &rime).or_else(|| of(&FINALS, &rime))?;
    Some(format!("{initial}{rime}"))
}

/// Whether `text` is zhuyin, with nothing beside it but spaces and marks.
#[must_use]
pub fn is_zhuyin(text: &str) -> bool {
    let is_symbol = |letter: char| ('ㄅ'..='ㄩ').contains(&letter);
    let is_tone = |letter: char| TONES.iter().any(|tone| tone.contains(letter));
    text.contains(is_symbol)
        && (text.chars()).all(|letter| is_symbol(letter) || is_tone(letter) || !is_letter(letter))
}

/// Whether `letter` is part of a syllable rather than a mark beside one. A
/// combining accent is, so that it is not taken for a break in one.
fn is_letter(letter: char) -> bool {
    letter.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each spelling pinyin changes for want of an initial or after one, and
    /// each tone, by its number and by its mark.
    #[test]
    fn a_syllable_is_written_as_the_ministry_writes_it() {
        for (pinyin, written) in [
            ("lang3", "ㄌㄤˇ"),
            ("lǎng", "ㄌㄤˇ"),
            ("Bei3", "ㄅㄟˇ"),
            ("ma1", "ㄇㄚ"),
            ("ma5", "˙ㄇㄚ"),
            ("ma", "˙ㄇㄚ"),
            ("zhi1", "ㄓ"),
            ("ri4", "ㄖˋ"),
            ("sī", "ㄙ"),
            ("ji1", "ㄐㄧ"),
            ("ju1", "ㄐㄩ"),
            ("quán", "ㄑㄩㄢˊ"),
            ("xiong2", "ㄒㄩㄥˊ"),
            ("zhong1", "ㄓㄨㄥ"),
            ("nu:3", "ㄋㄩˇ"),
            ("nu3", "ㄋㄨˇ"),
            ("lüè", "ㄌㄩㄝˋ"),
            ("liu4", "ㄌㄧㄡˋ"),
            ("gui4", "ㄍㄨㄟˋ"),
            ("dun4", "ㄉㄨㄣˋ"),
            ("yi1", "ㄧ"),
            ("yǔ", "ㄩˇ"),
            ("yuan2", "ㄩㄢˊ"),
            ("yong4", "ㄩㄥˋ"),
            ("wu3", "ㄨˇ"),
            ("weng1", "ㄨㄥ"),
            ("ang2", "ㄤˊ"),
            ("er2", "ㄦˊ"),
        ] {
            assert_eq!(zhuyin(pinyin).as_deref(), Some(written), "{pinyin}");
        }
    }

    /// 兒化 follows the syllable and its tone, and is no part of its rime:
    /// 個兒 is not read as a syllable `er` begins.
    #[test]
    fn a_retroflex_ending_follows_the_tone() {
        for (pinyin, written) in [
            ("gèr", "ㄍㄜˋㄦ"),
            ("piānr", "ㄆㄧㄢㄦ"),
            ("sher", "˙ㄕㄜㄦ"),
            ("r5", "ㄦ"),
            ("r", "ㄦ"),
        ] {
            assert_eq!(zhuyin(pinyin).as_deref(), Some(written), "{pinyin}");
        }
    }

    #[test]
    fn what_is_not_one_syllable_of_pinyin_has_no_zhuyin() {
        for text in [
            "",
            "A",
            "K",
            "OK",
            "w",
            "zh4",
            "xx5",
            "m2",
            "iàn",
            "yia1",
            "cíjì",
            "shi2ke4",
            "xīān",
            "德紅切",
            "hao0",
            "，",
        ] {
            assert_eq!(zhuyin(text), None, "{text}");
        }
    }

    #[test]
    fn a_line_of_zhuyin_is_told_from_text_that_holds_some() {
        for line in ["ㄆㄞ\u{3000}˙ㄗ", "ㄍㄜˋㄦ", "ㄍㄨㄛˋ ㄏㄞˇ ， ㄍㄜˋ"] {
            assert!(is_zhuyin(line), "{line}");
        }
        for line in ["", "ˇ", "，", "注音：ㄌㄤˇ", "ㄌㄤˇ lǎng", "library"] {
            assert!(!is_zhuyin(line), "{line}");
        }
    }
}
