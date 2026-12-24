//! The parts of a word: the dictionary words inside it, which a reader
//! looks at to see what 天 and 氣 mean apart from 天氣.

use std::ops::Range;

use crate::reader::lookup::Reader;

impl Reader {
    /// Every word an enabled dictionary holds inside `word` but the whole
    /// of it, as byte spans of `word`: left to right, and the longer first
    /// of two starting together, so 一唱百和 comes apart as 一, 唱, 百和,
    /// 百, 和.
    #[must_use]
    pub fn parts(&self, word: &str) -> Vec<Range<usize>> {
        let bounds: Vec<usize> = word
            .char_indices()
            .map(|(at, _)| at)
            .chain([word.len()])
            .collect();
        let mut found = Vec::new();
        for (from, &start) in bounds.iter().enumerate() {
            for &end in bounds[from + 1..].iter().rev() {
                let part = start..end;
                if part != (0..word.len()) && self.segmenter.holds(&word[part.clone()]) {
                    found.push(part);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use crate::dictionary::{CEDICT, Dictionary};
    use crate::reader::lookup::Reader;
    use crate::reader::test_fixture::dictionary as cedict;

    /// A dictionary holding an idiom and the words inside it.
    const IDIOM: &str = "\
一唱百和 一唱百和 [yi1 chang4 bai3 he4] /one sings, a hundred join in/
一 一 [yi1] /one/
唱 唱 [chang4] /to sing/
百和 百和 [bai3 he4] /a hundred in harmony/
百 百 [bai3] /hundred/
和 和 [he4] /and/
";

    #[test]
    fn a_words_parts_come_in_reading_order_longer_first() {
        let reader = Reader::load(IDIOM.as_bytes()).expect("the test dictionary");
        let word = "一唱百和";
        let parts: Vec<&str> = reader
            .parts(word)
            .into_iter()
            .map(|part| &word[part])
            .collect();
        assert_eq!(parts, ["一", "唱", "百和", "百", "和"]);
        assert!(
            reader.parts("一").is_empty(),
            "a character is its own whole"
        );
        assert!(
            reader.parts("天氣").is_empty(),
            "nothing held, nothing found"
        );
    }

    /// The lexicon a part is found in holds exactly what a card offers:
    /// with CC-CEDICT on the shelf and disabled, its words are parts no more.
    #[test]
    fn a_part_is_held_exactly_where_looking_it_up_finds_it() {
        let idiom = || Dictionary::from_cedict(IDIOM.as_bytes(), "成語").expect("it parses");
        let text = "今天天氣很好一唱百和你好";
        let bounds: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        for is_cedict_enabled in [true, false] {
            let reader = Reader::gathered(0, is_cedict_enabled, [(0, cedict()), (1, idiom())])
                .expect("CC-CEDICT arrived");
            for (from, &start) in bounds.iter().enumerate() {
                for &end in &bounds[from + 1..] {
                    let part = &text[start..end];
                    let held = reader.segmenter.holds(part);
                    assert_eq!(
                        held,
                        !reader.look_up(part, &[]).is_empty(),
                        "{part}, {CEDICT} {is_cedict_enabled}"
                    );
                }
            }
        }
    }
}
