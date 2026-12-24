//! What a query may not attend, and the rules that decide it.

use burn::prelude::*;

/// The positions a mask is built over, and the rules that narrow what a
/// query may reach among them.
///
/// `cached` and `appended` name the written part of the key axis: the
/// positions a stack has already attended, and the ones being added now. The
/// queries are the appended half; the keys are the whole buffer, of which
/// those two are the front.
#[derive(Debug, Clone, Copy)]
pub struct Attended<'a> {
    /// Positions already attended, which the appended ones follow.
    pub cached: usize,
    /// Positions being appended, which are also the queries.
    pub appended: usize,
    /// Positions the key buffer holds. What lies past the written ones is
    /// later than every query, so the causal rule already forbids it.
    ///
    /// Never fewer than `cached + appended`, which is what a buffer holding
    /// less than has been written into it would be.
    pub capacity: usize,
    /// How many positions, counting itself, a query may reach back over.
    pub sliding_window: Option<usize>,
    /// Leading positions of each row that are padding, which no query in
    /// that row may attend. Empty where every row is real throughout.
    pub padding: &'a [usize],
}

/// The pairs a query may not attend, marked by `true`, shaped
/// `(rows, 1, appended, capacity)`.
///
/// Three rules forbid: a position later than the query, a position further
/// back than the window reaches, and a padding position, which belongs to no
/// sentence. A query is always left its own position, because a row that
/// forbids everything is a row softmax divides by zero — which is what a
/// padding query would otherwise be.
///
/// The unwritten tail of the buffer needs no rule of its own: it is later
/// than every query, which is what the first rule already says.
///
/// `None` is what forbids nothing, which is one appended position over a
/// full buffer with no window and no padding. The caller passes it on as no
/// mask at all rather than filling with a mask of all falses.
///
/// # Panics
///
/// Panics in debug builds if more has been written than the buffer holds,
/// which would leave a query forbidding every position it has.
#[must_use]
pub fn attention_mask(attended: &Attended<'_>, device: &Device) -> Option<Tensor<4, Bool>> {
    let written = attended.cached + attended.appended;
    debug_assert!(
        written <= attended.capacity,
        "{written} positions written into a buffer of {}",
        attended.capacity
    );
    let window = attended.sliding_window.filter(|window| *window < written);
    let padding = attended.padding.iter().any(|padding| *padding > 0);

    if attended.appended == 1 && window.is_none() && !padding && written == attended.capacity {
        return None;
    }

    // The queries sit at `cached..written` of a key axis running
    // `0..capacity`, which is the offset each triangle is taken at.
    let square = [1, 1, attended.appended, attended.capacity];
    let start = attended.cached as i64;
    let later = Tensor::<4, Bool>::tril_mask(square, start, device);
    let mut forbidden = match window {
        Some(window) => later.bool_or(Tensor::triu_mask(square, start + 1 - window as i64, device)),
        None => later,
    };

    if padding {
        let rows = attended.padding.len();
        let shape = [rows, 1, attended.appended, attended.capacity];
        let counts: Vec<i32> = attended
            .padding
            .iter()
            .map(|padding| *padding as i32)
            .collect();
        let counts =
            Tensor::<1, Int>::from_ints(counts.as_slice(), device).reshape([rows, 1, 1, 1]);
        let keys = Tensor::<1, Int>::arange(0..attended.capacity as i64, device).reshape([
            1,
            1,
            1,
            attended.capacity,
        ]);

        forbidden = forbidden
            .expand(shape)
            .bool_or(keys.lower(counts).expand(shape))
            .bool_and(Tensor::<4, Bool>::diag_mask(square, start, device).expand(shape));
    }

    Some(forbidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask over a buffer holding exactly what is written, which is what
    /// every rule but the unwritten tail is about.
    fn mask(
        cached: usize,
        appended: usize,
        sliding_window: Option<usize>,
        padding: &[usize],
    ) -> Option<Tensor<4, Bool>> {
        reaching(cached + appended, cached, appended, sliding_window, padding)
    }

    fn reaching(
        capacity: usize,
        cached: usize,
        appended: usize,
        sliding_window: Option<usize>,
        padding: &[usize],
    ) -> Option<Tensor<4, Bool>> {
        attention_mask(
            &Attended {
                cached,
                appended,
                capacity,
                sliding_window,
                padding,
            },
            &Device::flex(),
        )
    }

    fn bools(mask: Option<Tensor<4, Bool>>) -> Vec<bool> {
        mask.expect("a mask forbidding something")
            .into_data()
            .as_slice::<bool>()
            .expect("bool data")
            .to_vec()
    }

    fn forbidden(
        cached: usize,
        appended: usize,
        sliding_window: Option<usize>,
        padding: &[usize],
    ) -> Vec<bool> {
        bools(mask(cached, appended, sliding_window, padding))
    }

    /// Each rule, as the mask it makes over (capacity, cached, appended,
    /// window).
    #[test]
    fn the_mask_forbids_what_each_rule_forbids() {
        let rows: [(&str, (usize, usize, usize, Option<usize>), &[bool]); 5] = [
            (
                "the later positions",
                (3, 0, 3, None),
                &[
                    false, true, true, //
                    false, false, true, //
                    false, false, false,
                ],
            ),
            (
                // A window of `w` leaves each query itself and the `w - 1`
                // before it.
                "the distant past, past a window",
                (4, 0, 4, Some(2)),
                &[
                    false, true, true, true, //
                    false, false, true, true, //
                    true, false, false, true, //
                    true, true, false, false,
                ],
            ),
            (
                // What the square mask could not express: one query reaching
                // back over cached positions, stopping where the window does.
                "a window reaching back through the cache",
                (3, 2, 1, Some(2)),
                &[true, false, false],
            ),
            (
                // All but a pass's last step leaves a tail nothing has
                // written, which the causal rule forbids without a rule of
                // its own.
                "the unwritten tail",
                (6, 4, 1, None),
                &[false, false, false, false, false, true],
            ),
            (
                "a prefill short of the buffer, and the rest of it",
                (4, 0, 3, None),
                &[
                    false, true, true, true, //
                    false, false, true, true, //
                    false, false, false, true,
                ],
            ),
        ];

        for (rule, (capacity, cached, appended, window), expected) in rows {
            assert_eq!(
                bools(reaching(capacity, cached, appended, window, &[])),
                expected,
                "{rule}"
            );
        }
    }

    /// A window wider than the positions in hand forbids nothing the causal
    /// rule does not, rather than underflowing into a mask that forbids
    /// everything.
    #[test]
    fn a_window_wider_than_the_positions_changes_nothing() {
        assert_eq!(forbidden(0, 3, Some(8), &[]), forbidden(0, 3, None, &[]));
    }

    /// The key axis is the cache and the appended positions together, so a
    /// step is a rectangle rather than a square: one query, every position
    /// so far.
    #[test]
    fn the_mask_spans_what_the_cache_already_holds() {
        let spanning = mask(2, 2, None, &[]).expect("two positions forbid something");

        assert_eq!(spanning.dims(), [1, 1, 2, 4]);
        assert_eq!(
            forbidden(2, 2, None, &[]),
            [
                false, false, false, true, //
                false, false, false, false,
            ]
        );
    }

    /// One appended position filling the buffer has nothing left to forbid,
    /// and is left unmasked rather than masked with falses.
    #[test]
    fn a_lone_appended_position_filling_the_buffer_forbids_nothing() {
        assert!(mask(4, 1, None, &[]).is_none());
        assert!(mask(4, 1, Some(2), &[]).is_some());
        assert!(mask(4, 1, None, &[1]).is_some());
    }

    /// Padding belongs to one row of the batch, so forbidding it must not
    /// reach the rows that have none.
    #[test]
    fn padding_is_forbidden_to_its_own_row_only() {
        let padded = mask(0, 2, None, &[1, 0]).expect("padding forbids something");

        assert_eq!(padded.dims(), [2, 1, 2, 2]);
        assert_eq!(
            forbidden(0, 2, None, &[1, 0]),
            [
                false, true, //
                true, false, //
                false, true, //
                false, false,
            ]
        );
    }

    /// Padding forbids a padding query every position it could attend, and a
    /// query that attends nothing is a softmax dividing by zero. Its own
    /// position is what it is left, whether or not the buffer runs on past
    /// what is written.
    #[test]
    fn no_query_is_forbidden_every_position() {
        let exact = [
            false, true, true, //
            true, false, true, //
            true, true, false,
        ];
        let longer = [
            false, true, true, true, //
            true, false, true, true, //
            true, true, false, true,
        ];

        for (capacity, expected) in [(3, exact.as_slice()), (4, longer.as_slice())] {
            let rows = bools(reaching(capacity, 0, 3, None, &[2]));

            for (query, row) in rows.chunks(capacity).enumerate() {
                assert!(
                    row.contains(&false),
                    "query {query} of {capacity} attends nothing: {row:?}"
                );
            }
            assert_eq!(rows, expected);
        }
    }
}
