//! Turning CC-CEDICT's numbered readings into tone marks.

use std::borrow::Cow;

/// Each markable vowel and its first, second, third, and fourth tones.
const TONE_MARKS: [(char, [char; 4]); 6] = [
    ('a', ['ā', 'á', 'ǎ', 'à']),
    ('e', ['ē', 'é', 'ě', 'è']),
    ('i', ['ī', 'í', 'ǐ', 'ì']),
    ('o', ['ō', 'ó', 'ǒ', 'ò']),
    ('u', ['ū', 'ú', 'ǔ', 'ù']),
    ('ü', ['ǖ', 'ǘ', 'ǚ', 'ǜ']),
];

/// The tone that carries no mark.
const NEUTRAL_TONE: u32 = 5;

/// The tones a mark exists for, and so the only ones [`mark`] may be asked
/// for.
const MARKED_TONES: std::ops::Range<u32> = 1..NEUTRAL_TONE;

/// Renders a numbered reading with tone marks: `ni3 hao3` becomes `nǐ hǎo`,
/// `nu:3` becomes `nǚ`.
///
/// A syllable this cannot read - one with no tone number, or none whose
/// vowel a mark can sit on - passes through unchanged, because CC-CEDICT's
/// reading field also carries punctuation and Latin fragments.
#[must_use]
pub fn render_pinyin(numbered: &str) -> String {
    let mut rendered = String::with_capacity(numbered.len());
    for (index, syllable) in numbered.split(' ').enumerate() {
        if index > 0 {
            rendered.push(' ');
        }
        render_syllable(syllable, &mut rendered);
    }
    rendered
}

/// The tone of one numbered syllable, 1 to 5: `hang2` gives 2. `None` for
/// a syllable with no tone number - punctuation, a Latin fragment.
#[must_use]
pub fn syllable_tone(syllable: &str) -> Option<u8> {
    syllable
        .chars()
        .last()
        .and_then(|last| last.to_digit(10))
        .filter(|tone| (1..=NEUTRAL_TONE).contains(tone))
        .and_then(|tone| u8::try_from(tone).ok())
}

/// The tone of a syllable of pinyin, by its number or else by its one mark.
#[must_use]
pub fn tone_of(syllable: &str) -> Option<u8> {
    syllable_tone(syllable).or_else(|| marked_tone(syllable))
}

fn render_syllable(syllable: &str, rendered: &mut String) {
    let Some(tone) = syllable.chars().last().and_then(|last| last.to_digit(10)) else {
        rendered.push_str(&fold_umlaut(syllable));
        return;
    };
    let body = fold_umlaut(&syllable[..syllable.len() - 1]);
    if tone == NEUTRAL_TONE {
        rendered.push_str(&body);
        return;
    }
    let letters: Vec<char> = body.chars().collect();
    let Some(target) = tone_target(&letters).filter(|_| MARKED_TONES.contains(&tone)) else {
        rendered.push_str(syllable);
        return;
    };
    for (index, letter) in letters.into_iter().enumerate() {
        rendered.push(if index == target {
            mark(letter, tone)
        } else {
            letter
        });
    }
}

/// CC-CEDICT spells ü as `u:`.
fn fold_umlaut(syllable: &str) -> Cow<'_, str> {
    if syllable.contains(':') {
        Cow::Owned(syllable.replace("u:", "ü").replace("U:", "Ü"))
    } else {
        Cow::Borrowed(syllable)
    }
}

/// Where the mark sits: on the `a` if there is one, else the `o`, else the
/// `e`, else the last vowel - which is what puts it on the `u` of `liu` and
/// the `i` of `gui`.
fn tone_target(letters: &[char]) -> Option<usize> {
    for wanted in ['a', 'o', 'e'] {
        if let Some(index) = letters.iter().position(|&letter| lowered(letter) == wanted) {
            return Some(index);
        }
    }
    letters.iter().rposition(|&letter| {
        TONE_MARKS
            .iter()
            .any(|&(plain, _)| plain == lowered(letter))
    })
}

/// The tone a written syllable's one tone mark stands for, 1 to 4: `hǎo`
/// gives 3. `None` where it carries no mark, or more than one, as syllables
/// run together do (`bōrě`).
#[must_use]
pub(super) fn marked_tone(syllable: &str) -> Option<u8> {
    let mut tones = (syllable.chars()).filter_map(|letter| unmarked(lowered(letter)));
    let (_, tone) = tones.next()?;
    tones.next().is_none().then_some(tone)
}

/// The vowel under a tone mark and the tone it stands for, 1 to 4, of a
/// lowercase letter that carries one.
fn unmarked(letter: char) -> Option<(char, u8)> {
    (TONE_MARKS.iter()).find_map(|&(plain, marked)| {
        let at = marked.iter().position(|&mark| mark == letter)?;
        Some((plain, at as u8 + 1))
    })
}

/// A syllable's letters in lowercase with its tone taken off, by its number
/// or by its marks: `Lu:4` and `lǜ` both give `lü`.
pub(super) fn toneless(syllable: &str) -> String {
    let numberless = match syllable_tone(syllable) {
        Some(_) => &syllable[..syllable.len() - 1],
        None => syllable,
    };
    (fold_umlaut(numberless).chars())
        .map(lowered)
        .map(|letter| unmarked(letter).map_or(letter, |(plain, _)| plain))
        .collect()
}

fn mark(vowel: char, tone: u32) -> char {
    let Some(&(_, marked)) = TONE_MARKS
        .iter()
        .find(|&&(plain, _)| plain == lowered(vowel))
    else {
        return vowel;
    };
    let marked = marked[tone as usize - 1];
    if vowel.is_uppercase() {
        marked.to_uppercase().next().unwrap_or(marked)
    } else {
        marked
    }
}

fn lowered(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A marked syllable gives the tone of its one mark, a capital's too;
    /// one with none, or with two, gives none.
    #[test]
    fn a_marked_syllable_gives_its_one_marks_tone() {
        assert_eq!(marked_tone("hǎo"), Some(3));
        assert_eq!(marked_tone("Qī"), Some(1));
        assert_eq!(marked_tone("nǜ"), Some(4));
        assert_eq!(marked_tone("de"), None);
        assert_eq!(marked_tone("bōrě"), None);
    }

    /// The tone mark goes on an a wherever it sits, else an o, else an e,
    /// else the last vowel; the file's u: is ü, the neutral tone loses its
    /// digit unmarked, and a capital keeps its case under the mark.
    #[test]
    fn the_mark_lands_on_the_vowel_pinyin_puts_it_on() {
        for (numbered, rendered) in [
            ("hao3", "hǎo"),
            ("jian1", "jiān"),
            ("gou3", "gǒu"),
            ("hen3", "hěn"),
            ("lu:e4", "lüè"),
            ("liu4", "liù"),
            ("gui4", "guì"),
            ("nu:3", "nǚ"),
            ("nu:5", "nü"),
            ("de5", "de"),
            ("ma5", "ma"),
            ("Bei3 jing1", "Běi jīng"),
            ("Ou1", "Ōu"),
        ] {
            assert_eq!(render_pinyin(numbered), rendered, "{numbered}");
        }
    }

    #[test]
    fn every_syllable_of_a_reading_is_rendered() {
        assert_eq!(render_pinyin("ni3 hao3"), "nǐ hǎo");
        assert_eq!(render_pinyin("lang3 du2"), "lǎng dú");
    }

    #[test]
    fn a_syllable_gives_its_tone_and_an_untoned_one_none() {
        assert_eq!(syllable_tone("hang2"), Some(2));
        assert_eq!(syllable_tone("de5"), Some(5));
        assert_eq!(syllable_tone("A"), None);
        assert_eq!(syllable_tone("m0"), None);
    }

    #[test]
    fn what_cannot_be_read_passes_through() {
        assert_eq!(render_pinyin("xx5"), "xx");
        assert_eq!(render_pinyin("m4"), "m4");
        assert_eq!(render_pinyin("·"), "·");
        assert_eq!(render_pinyin(""), "");
        assert_eq!(render_pinyin("hao３"), "hao３");
    }
}
