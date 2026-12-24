//! Text and headwords folded into one script for matching: each Traditional
//! character written as its Simplified form, everything else as it is.
//!
//! One character always becomes one character, so a span found in folded
//! text is the same characters of the text it came from.

use std::sync::OnceLock;

/// `OpenCC`'s character table with Unihan's `kSimplifiedVariant` beneath it,
/// one pair a line, as `scripts/fold-table.py` writes it.
const TABLE: &str = include_str!("fold.tsv");

/// The table, sorted by its Traditional character.
fn pairs() -> &'static [(char, char)] {
    static PAIRS: OnceLock<Vec<(char, char)>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        let mut pairs: Vec<(char, char)> = TABLE
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let mut characters = line.chars();
                let traditional = characters.next()?;
                let simplified = characters.nth(1)?;
                Some((traditional, simplified))
            })
            .collect();
        pairs.sort_unstable();
        pairs
    })
}

/// One character, folded.
#[must_use]
pub fn fold_char(character: char) -> char {
    let pairs = pairs();
    pairs
        .binary_search_by_key(&character, |&(traditional, _)| traditional)
        .map_or(character, |at| pairs[at].1)
}

/// A text, folded.
#[must_use]
pub fn fold(text: &str) -> String {
    text.chars().map(fold_char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_traditional_character_folds_to_its_simplified_form() {
        assert_eq!(fold("朗讀天氣"), "朗读天气");
    }

    #[test]
    fn a_character_with_several_forms_folds_to_the_one_that_differs() {
        assert_eq!(fold_char('乾'), '干');
    }

    #[test]
    fn what_has_no_other_form_is_left_as_it_is() {
        assert_eq!(fold("你好, world 1"), "你好, world 1");
    }

    #[test]
    fn folding_twice_changes_nothing() {
        assert!(
            pairs()
                .iter()
                .all(|&(_, simplified)| fold_char(simplified) == simplified)
        );
    }

    #[test]
    fn the_table_holds_every_pair_the_script_wrote() {
        let written = TABLE.lines().filter(|line| !line.starts_with('#')).count();
        assert_eq!(pairs().len(), written);
        assert!(written > 6000, "{written}");
    }
}
