//! What both CPU voices do to a sentence before their own lexicons read it:
//! its numbers and signs written as they are said, the rules a voice ships
//! put to it, and each byte written kept with the word it was written for;
//! and a run of symbols too long to say at once cut where it pauses.

mod numbers;
mod per_cent;
mod rules;

pub(in crate::tts) use self::numbers::Script;
use self::per_cent::SpelledOut;
pub(in crate::tts) use self::per_cent::is_in_a_number;
pub(in crate::tts) use self::rules::Rules;
#[cfg(test)]
pub(in crate::tts) use self::rules::rewriting;

/// `text` with its numbers written as they are said in `script`, and then
/// every per cent sign before its number.
pub(in crate::tts) fn spell_out(text: &str, script: Script) -> SpelledOut {
    let (said, read) = numbers::respelled(text, script);
    let spelled = per_cent::spell_out(&said);
    SpelledOut {
        read: composed(&spelled.read, &read),
        ..spelled
    }
}

/// What a text written from another, which was itself written from a
/// third, read of that third: `outer` is how many bytes of the middle text
/// had been read at each byte written, and `inner` the same of the middle.
pub(in crate::tts) fn composed(outer: &[usize], inner: &[usize]) -> Vec<usize> {
    outer
        .iter()
        .map(|bytes| bytes.checked_sub(1).map_or(0, |last| inner[last]))
        .collect()
}

/// Where each of `words` ends in the text they make together.
pub(in crate::tts) fn word_ends(words: &[&str]) -> Vec<usize> {
    words
        .iter()
        .scan(0, |end, word| {
            *end += word.len();
            Some(*end)
        })
        .collect()
}

/// The word a byte written once `read` bytes of the text had been read
/// was written for: the first whose end that is not past, or the last.
pub(in crate::tts) fn word_at(ends: &[usize], read: usize) -> usize {
    ends.partition_point(|&end| end < read)
        .min(ends.len().saturating_sub(1))
}

/// `ids` in pieces of at most `reach`, each cut after the last of the
/// best kind of `breaks` it holds, or at `reach` where it holds none.
pub(in crate::tts) fn pieces<'a>(
    ids: &'a [u32],
    reach: usize,
    breaks: &[Vec<u32>],
) -> Vec<&'a [u32]> {
    let mut pieces = Vec::new();
    let mut rest = ids;
    while rest.len() > reach {
        let within = &rest[..reach];
        let cut = breaks
            .iter()
            .find_map(|marks| within.iter().rposition(|id| marks.contains(id)))
            .map_or(reach, |last| last + 1);
        let (piece, after) = rest.split_at(cut);
        pieces.push(piece);
        rest = after;
    }
    if !rest.is_empty() {
        pieces.push(rest);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOP: u32 = 4;
    const COMMA: u32 = 3;

    fn breaks() -> Vec<Vec<u32>> {
        vec![vec![STOP], vec![COMMA]]
    }

    #[test]
    fn what_fits_is_one_piece() {
        assert_eq!(pieces(&[9, COMMA, 9], 3, &breaks()), [[9, COMMA, 9]]);
    }

    #[test]
    fn a_long_run_is_cut_after_its_last_sentence_before_any_comma() {
        let ids = [9, STOP, 9, COMMA, 9, 9];

        assert_eq!(pieces(&ids, 5, &breaks()), [&ids[..2], &ids[2..]]);
    }

    #[test]
    fn a_run_without_a_sentence_is_cut_after_its_last_comma() {
        let ids = [9, COMMA, 9, COMMA, 9, 9];

        assert_eq!(pieces(&ids, 5, &breaks()), [&ids[..4], &ids[4..]]);
    }

    #[test]
    fn a_run_without_a_mark_is_cut_where_it_stops_fitting() {
        let ids = [9; 7];

        assert_eq!(
            pieces(&ids, 3, &breaks()),
            [&ids[..3], &ids[..3], &ids[..1]]
        );
    }
}
