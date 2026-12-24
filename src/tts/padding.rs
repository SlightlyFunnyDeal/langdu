//! Rows of unequal length, laid out as one rectangle.
//!
//! Left rather than right, and for one reason: it puts every row's last real
//! position in the batch's last column. That is the position generation
//! continues from, so one hidden state per row is what a model carries
//! forward, and appending a position advances every row at once.
//!
//! A padding position belongs to no row's sequence and no query may attend
//! one, so what it holds is never read — which is why the filler is the
//! caller's to name and this says nothing about it.

/// Where the padding of each row of a batch ends.
///
/// One place computes it, because the layout and the mask built from it have
/// to agree: a batch padded by one rule and masked by another is a row
/// attending a position that belongs to another sentence. That pairing is
/// [`crate::tts::decoder::StackConfig::state_over`], which takes one of these rather than
/// a width and a padding stated apart.
#[derive(Debug, Clone)]
pub(crate) struct Padded {
    padding: Vec<usize>,
    width: usize,
}

impl Padded {
    /// Pads every row on the left to the length of the longest.
    #[must_use]
    pub(crate) fn over(lengths: impl IntoIterator<Item = usize>) -> Self {
        let lengths: Vec<usize> = lengths.into_iter().collect();
        let width = lengths.iter().copied().max().unwrap_or(0);

        Self {
            padding: lengths.into_iter().map(|length| width - length).collect(),
            width,
        }
    }

    /// Positions each row holds, padding included.
    #[must_use]
    pub(crate) const fn width(&self) -> usize {
        self.width
    }

    /// Rows in the batch.
    #[must_use]
    pub(crate) const fn rows(&self) -> usize {
        self.padding.len()
    }

    /// Whether the batch has no positions at all.
    #[must_use]
    #[cfg(test)]
    pub(crate) const fn is_empty(&self) -> bool {
        self.width == 0
    }

    /// How many leading positions of each row are padding.
    #[must_use]
    pub(crate) fn padding(&self) -> &[usize] {
        &self.padding
    }

    /// Positions left inside `reach` once this batch has been read, capped at
    /// `wanted`.
    ///
    /// Zero is a batch with no room to generate at all, which each caller
    /// refuses in its own words — but the arithmetic that decides it is one
    /// rule, since a budget of zero reached by a wrong `saturating_sub` is a
    /// model asked for nothing rather than told why.
    #[must_use]
    pub(crate) const fn room_within(&self, reach: usize, wanted: usize) -> usize {
        let room = reach.saturating_sub(self.width);

        if room < wanted { room } else { wanted }
    }

    /// One row's values, behind the filler that pads it out to the width.
    pub(crate) fn row<'a, T: Copy + 'a>(
        &self,
        row: usize,
        values: &'a [T],
        filler: T,
    ) -> impl Iterator<Item = T> + 'a {
        let padding = self.padding.get(row).copied().unwrap_or(0);

        std::iter::repeat_n(filler, padding).chain(values.iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shorter_rows_are_padded_on_the_left() {
        let padded = Padded::over([2, 5, 4]);

        assert_eq!(padded.width(), 5);
        assert_eq!(padded.rows(), 3);
        assert_eq!(padded.padding(), [3, 0, 1]);
    }

    #[test]
    fn a_row_carries_its_own_values_after_its_filler() {
        let padded = Padded::over([1, 3]);

        let short: Vec<u32> = padded.row(0, &[7], 0).collect();
        let long: Vec<u32> = padded.row(1, &[7, 8, 9], 0).collect();

        assert_eq!(short, [0, 0, 7]);
        assert_eq!(long, [7, 8, 9]);
    }

    /// Every row ends in the same column whatever its length, which is what
    /// lets one appended position advance the whole batch.
    #[test]
    fn every_row_ends_in_the_last_column() {
        let padded = Padded::over([1, 3]);

        let laid: Vec<u32> = padded
            .row(0, &[7], 0)
            .chain(padded.row(1, &[7, 8, 9], 0))
            .collect();

        assert_eq!(laid, [0, 0, 7, 7, 8, 9]);
        assert_eq!(laid[padded.width() - 1], 7);
        assert_eq!(laid[2 * padded.width() - 1], 9);
    }

    /// What is left of the checkpoint's reach, and no more than was asked
    /// for.
    #[test]
    fn the_room_left_is_what_the_batch_did_not_take() {
        let padded = Padded::over([2, 5]);

        assert_eq!(padded.room_within(20, 100), 15);
        assert_eq!(padded.room_within(20, 4), 4);
        assert_eq!(padded.room_within(5, 100), 0);
        assert_eq!(padded.room_within(2, 100), 0);
    }

    #[test]
    fn rows_of_one_length_are_padded_by_nothing() {
        let padded = Padded::over([4, 4]);

        assert_eq!(padded.padding(), [0, 0]);
        assert!(!padded.is_empty());
    }

    #[test]
    fn no_rows_at_all_is_empty() {
        let padded = Padded::over([]);

        assert_eq!(padded.rows(), 0);
        assert!(padded.is_empty());
    }
}
