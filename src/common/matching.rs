//! Fuzzy ranking for what the palette offers.
//!
//! Wraps the matcher so the rest of the palette asks one question - which
//! of these, in what order - and never sees a pattern or a scoring buffer.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// The scoring engine, kept rather than built per keystroke because
/// building one allocates a slab worth keeping between them.
pub struct Fuzzy(Matcher);

impl std::fmt::Debug for Fuzzy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Fuzzy")
    }
}

impl Default for Fuzzy {
    fn default() -> Self {
        Self(Matcher::new(Config::DEFAULT))
    }
}

impl Fuzzy {
    /// Which of `candidates` match `query`, best first, as indices into it.
    ///
    /// An empty query matches everything and reorders nothing, which is
    /// what a freshly opened palette lists. What does not match is dropped.
    pub fn rank<T: AsRef<str>>(&mut self, query: &str, candidates: &[T]) -> Vec<usize> {
        if query.is_empty() {
            return (0..candidates.len()).collect();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut buffer = Vec::new();
        let mut scored: Vec<(usize, u32)> = candidates
            .iter()
            .enumerate()
            .filter_map(|(at, candidate)| {
                let haystack = Utf32Str::new(candidate.as_ref(), &mut buffer);
                pattern
                    .score(haystack, &mut self.0)
                    .map(|score| (at, score))
            })
            .collect();
        // Stable by score, so candidates that score alike keep the order
        // the table put them in - which is what a reader reaches for most.
        scored.sort_by(|(_, ours), (_, theirs)| theirs.cmp(ours));
        scored.into_iter().map(|(at, _)| at).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Fuzzy;

    const COMMANDS: [&str; 3] = ["page-next", "page-go", "quit"];

    #[test]
    fn an_empty_query_offers_everything_in_the_order_given() {
        assert_eq!(Fuzzy::default().rank("", &COMMANDS), [0, 1, 2]);
    }

    #[test]
    fn a_query_drops_what_does_not_match() {
        assert_eq!(Fuzzy::default().rank("quit", &COMMANDS), [2]);
    }

    /// Fuzzy rather than a prefix: the letters have to appear in order and
    /// nothing more, which is what makes a half-remembered name findable.
    #[test]
    fn letters_scattered_through_a_name_still_find_it() {
        assert_eq!(Fuzzy::default().rank("pgo", &COMMANDS), [1]);
    }

    #[test]
    fn a_query_matching_nothing_offers_nothing() {
        assert_eq!(Fuzzy::default().rank("zzz", &COMMANDS), [] as [usize; 0]);
    }
}
