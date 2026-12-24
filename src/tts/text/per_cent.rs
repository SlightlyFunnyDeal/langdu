//! A per cent or per mille sign after a number, written out where it is
//! read: before the number, `1.5%` as `百分之1.5`, since a voice that skips
//! the sign says a different number.

/// Each sign, and what it is read as.
const SIGNS: [(char, &str); 3] = [('%', "百分之"), ('％', "百分之"), ('‰', "千分之")];

/// What a number is written in besides ASCII digits: numerals in either
/// script. 一 among them is counted, as in 十一 and 一九四九.
const NUMERALS: &str = "零〇一二三四五六七八九十百千萬億兩\u{4e07}\u{4ebf}\u{4e24}";

/// What carries a number on past its whole part, but does not start one.
const POINTS: &str = ".點\u{70b9}";

/// A text with its signs written out.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::tts) struct SpelledOut {
    pub(in crate::tts) text: String,
    /// For each byte of `text`, how many bytes of the text it was written
    /// from had been read by then. What is written for a sign is written as
    /// its number's first character is read, so it falls in that number's
    /// word.
    pub(in crate::tts) read: Vec<usize>,
    /// Where in `text` each sign's reading ends.
    pub(in crate::tts) inserted: Vec<usize>,
}

/// `text` with every sign that follows a number read before the number.
pub(super) fn spell_out(text: &str) -> SpelledOut {
    let mut spelled = SpelledOut::default();
    let mut number = None;
    for (at, character) in text.char_indices() {
        if let (Some(start), Some(said)) = (number, read_as(character)) {
            spelled.insert(start, said);
            number = None;
            continue;
        }
        number = match number {
            Some(start) if is_in_a_number(character) => Some(start),
            _ => is_of_a_number(character).then_some(spelled.text.len()),
        };
        spelled.text.push(character);
        let read = at + character.len_utf8();
        spelled
            .read
            .extend(std::iter::repeat_n(read, character.len_utf8()));
    }
    spelled
}

impl SpelledOut {
    /// Writes `said` in front of the number starting at `start`.
    fn insert(&mut self, start: usize, said: &str) {
        let read = self.read[start];
        self.text.insert_str(start, said);
        self.read
            .splice(start..start, std::iter::repeat_n(read, said.len()));
        self.inserted.push(start + said.len());
    }
}

fn read_as(character: char) -> Option<&'static str> {
    SIGNS
        .iter()
        .find(|(sign, _)| *sign == character)
        .map(|(_, said)| *said)
}

/// Whether `character` starts a number.
fn is_of_a_number(character: char) -> bool {
    character.is_ascii_digit() || NUMERALS.contains(character)
}

/// Whether `character` is part of a number, its point among them.
pub(in crate::tts) fn is_in_a_number(character: char) -> bool {
    is_of_a_number(character) || POINTS.contains(character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_is_read_before_its_number_and_written_as_the_number_is_read() {
        let spelled = spell_out("漲1.5%。");

        assert_eq!(spelled.text, "漲百分之1.5。");
        let per_cent = "百分之".len();
        assert_eq!(spelled.inserted, [3 + per_cent]);
        assert_eq!(&spelled.read[..3], [3; 3]);
        assert_eq!(&spelled.read[3..3 + per_cent], [4; 9]);
        assert_eq!(&spelled.read[3 + per_cent..], [4, 5, 6, 10, 10, 10]);
    }

    #[test]
    fn numerals_and_every_sign_are_read_and_two_numbers_stay_two() {
        assert_eq!(spell_out("五十％").text, "百分之五十");
        assert_eq!(spell_out("2‰").text, "千分之2");
        let spelled = spell_out("從5%升到12.25%");
        assert_eq!(spelled.text, "從百分之5升到百分之12.25");
        assert_eq!(spell_out("5%10%").text, "百分之5百分之10");
        assert!(spelled.read.is_sorted());
    }

    #[test]
    fn a_sign_with_no_number_and_a_number_with_no_sign_are_kept() {
        assert_eq!(spell_out("好%與2026年").text, "好%與2026年");
        assert_eq!(spell_out(".5%").text, ".百分之5");
        assert_eq!(spell_out(""), SpelledOut::default());
    }
}
