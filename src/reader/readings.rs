//! How a character alone, or a word with two readings, is commonly read.
//!
//! CC-CEDICT lists a headword's readings alphabetically, so the first is
//! often a rare one: 上 is `shang3` before it is `shang4`.

use std::sync::OnceLock;

/// The headwords whose common reading is not the one CC-CEDICT lists first,
/// one `word TAB reading` a line, as `scripts/readings-table.py` writes it.
const TABLE: &str = include_str!("../../assets/readings/common.tsv");

/// The table, sorted by its headword.
pub(super) fn table() -> &'static [(&'static str, &'static str)] {
    static ROWS: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows: Vec<(&str, &str)> = TABLE
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('\t'))
            .collect();
        rows.sort_unstable();
        rows
    })
}

/// The numbered reading `word` commonly has, of the readings CC-CEDICT
/// lists for it: the table's, else the first, a common word's before a
/// proper noun's, which is capitalised.
pub(super) fn common<'a>(word: &str, listed: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let rows = table();
    if let Ok(at) = rows.binary_search_by_key(&word, |&(word, _)| word) {
        return Some(rows[at].1);
    }
    let mut listed = listed.into_iter();
    let first = listed.next()?;
    let is_proper = |reading: &str| reading.starts_with(char::is_uppercase);
    if !is_proper(first) {
        return Some(first);
    }
    Some(listed.find(|reading| !is_proper(reading)).unwrap_or(first))
}
