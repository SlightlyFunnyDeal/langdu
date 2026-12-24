//! A word rewritten for a voice that reads through a lexicon of its own,
//! rather than for a reader: in the script that lexicon holds.

use std::borrow::Cow;

use crate::dictionary::{Dictionary, EntryRef, fold};

/// A word in Simplified, as [`simplified_word`] writes it.
pub fn simplified<'a>(word: &'a str, cedict: &'a Dictionary) -> Cow<'a, str> {
    simplified_word(word, &cedict.look_up(word))
}

/// The Simplified headword of the entry the word is the Traditional form
/// of, unless some entry spells it the same in both scripts - a character
/// that is also its own Simplified form is read as it is written. A word no
/// entry is spelled as, which another dictionary's lexicon split out, is
/// folded a character at a time.
fn simplified_word<'a>(word: &'a str, entries: &[EntryRef<'a>]) -> Cow<'a, str> {
    let is_both = entries
        .iter()
        .any(|entry| entry.headwords().eq(std::iter::once(word)));
    if is_both {
        return Cow::Borrowed(word);
    }
    entries
        .iter()
        .find(|entry| entry.headwords().next() == Some(word))
        .map_or_else(
            || Cow::Owned(fold(word)),
            |entry| Cow::Borrowed(entry.headwords().nth(1).unwrap_or(word)),
        )
}

/// A word in Traditional: the Traditional headword of the entry it is the
/// Simplified form of, unless some entry is headed by it as it stands - a
/// word that is Traditional already, or the same in both scripts, is left
/// alone. A word no entry is spelled as is taken a character at a time,
/// and a character with two Traditional forms takes the first it is
/// listed under.
pub fn traditional<'a>(word: &'a str, cedict: &'a Dictionary) -> Cow<'a, str> {
    if let Some(whole) = traditional_headword(word, cedict) {
        return Cow::Borrowed(whole);
    }
    let mut written = String::with_capacity(word.len());
    for (at, character) in word.char_indices() {
        let character = &word[at..at + character.len_utf8()];
        written.push_str(traditional_headword(character, cedict).unwrap_or(character));
    }
    Cow::Owned(written)
}

fn traditional_headword<'a>(word: &'a str, cedict: &'a Dictionary) -> Option<&'a str> {
    let entries = cedict.look_up(word);
    if entries
        .iter()
        .any(|entry| entry.headwords().next() == Some(word))
    {
        return Some(word);
    }
    entries
        .iter()
        .find(|entry| entry.headwords().nth(1) == Some(word))
        .and_then(|entry| entry.headwords().next())
}

#[cfg(test)]
mod tests {
    use crate::reader::lookup::Reader;

    /// Its own few lines rather than the shared fixture, which other modules
    /// segment against: a word in each script, one the same in both, and a
    /// character that is its own Simplified form beside another.
    const CEDICT: &str = "\
銀行 银行 [yin2 hang2] /bank/
音樂 音乐 [yin1 yue4] /music/
重複 重复 [chong2 fu4] /to repeat/
今天 今天 [jin1 tian1] /today/
乾 干 [gan1] /dry/
乾 乾 [qian2] /the first trigram/
";

    fn reader() -> Reader {
        Reader::load(CEDICT.as_bytes()).expect("the fixture parses")
    }

    /// Each word written in the other script: by its entry where one holds
    /// it, a character at a time where none does, and left as it was where
    /// it needs no change or is a character that is its own other form.
    #[test]
    fn a_word_is_written_in_either_script() {
        let reader = reader();
        for (word, traditional) in [
            ("银行", "銀行"),
            ("音乐", "音樂"),
            ("銀行", "銀行"),
            ("今天", "今天"),
            ("乾", "乾"),
            ("GPU", "GPU"),
            ("，", "，"),
            ("干了", "乾了"),
        ] {
            assert_eq!(reader.traditional(word), traditional, "{word}");
        }
        for (word, simplified) in [
            ("銀行", "银行"),
            ("音樂", "音乐"),
            ("重複", "重复"),
            ("今天", "今天"),
            ("GPU", "GPU"),
            ("，", "，"),
            ("银行", "银行"),
            ("颱風", "台风"),
            ("乾", "乾"),
        ] {
            assert_eq!(reader.simplified(word), simplified, "{word}");
        }
    }
}
