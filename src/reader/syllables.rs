//! A word read a syllable a character, which tone colours and a pinyin row
//! are drawn from.

use crate::reader::lookup::Reader;

impl Reader {
    /// CC-CEDICT's numbered syllable for each character of `word`: the
    /// word's own reading where it gives one syllable a character, which
    /// is what settles a polyphone, and otherwise each character's common
    /// reading on its own. `None` for a character neither reads as one
    /// syllable.
    #[must_use]
    pub fn syllables(&self, word: &str) -> Vec<Option<&str>> {
        let count = word.chars().count();
        if count > 1
            && let Some(numbered) = self.pinyin(word)
        {
            let syllables: Vec<Option<&str>> = numbered.split(' ').map(Some).collect();
            if syllables.len() == count {
                return syllables;
            }
        }
        let mut utf8 = [0; 4];
        word.chars()
            .map(|character| {
                self.pinyin(character.encode_utf8(&mut utf8))
                    .filter(|numbered| !numbered.contains(' '))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::reader::lookup::Reader;
    use crate::reader::test_fixture::reader;

    /// A word's own reading wins, so a character takes the syllable it has
    /// in that word; one the dictionary lacks falls back a character at a
    /// time, and a character nothing reads has none.
    #[test]
    fn a_words_syllables_come_from_its_reading_or_else_its_characters() {
        let reader = reader();
        assert_eq!(reader.syllables("天氣"), [Some("tian1"), Some("qi4")]);
        assert_eq!(reader.syllables("很好"), [Some("hen3"), Some("hao3")]);
        assert_eq!(reader.syllables("你，"), [Some("ni3"), None]);
    }

    /// A character on its own reads as a common word, not as the surname
    /// or dynasty its entries may lead with.
    #[test]
    fn a_character_alone_reads_lowercase_before_a_proper_noun() {
        let cedict = "清 清 [Qing1] /Qing dynasty/\n清 清 [qing1] /clear/\n";
        let reader = Reader::load(cedict.as_bytes()).expect("the dictionary parses");
        assert_eq!(reader.syllables("清"), [Some("qing1")]);
    }
}
