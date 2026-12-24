//! Cutting a passage into the sentences a voice is handed one at a time.

use std::ops::Range;

/// Sentence-ending punctuation in Chinese and Western text. A newline also
/// ends a sentence, so pasted verse reads line by line.
const SENTENCE_ENDS: &[char] = &['。', '！', '？', '；', '…', '.', '!', '?', ';', '\n'];

/// What closes a quotation or an aside, and so belongs to the sentence an
/// end mark just before it ends rather than starting one of its own.
const CLOSERS: &[char] = &['」', '』', '）', '》', '】', '〉', '”', '’', ')', '"', '\''];

/// Splits a passage into the byte spans of its sentences.
///
/// Each span keeps its terminator, except a newline, which trims away with
/// the rest of the surrounding whitespace. Pieces that are whitespace alone
/// yield no span, so blank lines vanish rather than becoming empty
/// sentences. A point between two digits is a decimal rather than an end,
/// so `1.5%` is read as one number. What follows an end mark straight on -
/// a closing quote, or more end marks, as in `來了！」` or `什麼？！` - is
/// part of the sentence it ends, so no sentence is punctuation alone.
#[must_use]
pub fn split_sentences(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        if !SENTENCE_ENDS.contains(&character) || is_decimal_point(text, offset) {
            continue;
        }
        let mut end = offset + character.len_utf8();
        while character != '\n'
            && let Some(&(at, next)) = characters.peek()
            && trails_an_end(next)
        {
            end = at + next.len_utf8();
            characters.next();
        }
        spans.extend(trimmed_span(text, start..end));
        start = end;
    }
    spans.extend(trimmed_span(text, start..text.len()));
    spans
}

/// Whether `character`, coming straight after an end mark, belongs to the
/// sentence that mark ends. A newline never does: it ends a line of its own.
fn trails_an_end(character: char) -> bool {
    character != '\n' && (SENTENCE_ENDS.contains(&character) || CLOSERS.contains(&character))
}

/// Whether the character at `offset` is a `.` with a digit either side.
fn is_decimal_point(text: &str, offset: usize) -> bool {
    let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    text[offset..].starts_with('.')
        && is_digit(text[..offset].chars().next_back())
        && is_digit(text[offset + 1..].chars().next())
}

/// Whether `text` ends a sentence: its last mark, past any closing quote or
/// bracket, is one that ends one.
#[must_use]
pub fn is_finished(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(CLOSERS)
        .chars()
        .next_back()
        .is_some_and(|last| SENTENCE_ENDS.contains(&last))
}

pub(crate) fn trimmed_span(text: &str, piece: Range<usize>) -> Option<Range<usize>> {
    let raw = &text[piece.start..piece.end];
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let start = piece.start + (raw.len() - raw.trim_start().len());
    Some(start..start + trimmed.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<&str> {
        split_sentences(text)
            .into_iter()
            .map(|span| &text[span])
            .collect()
    }

    #[test]
    fn a_sentence_is_finished_by_its_end_mark_past_any_closer() {
        assert!(is_finished("他說：「我們會努力。」"));
        assert!(is_finished("Done!"));
        assert!(!is_finished(
            "重返4萬2！台積電喊衝，指數漲逾1100點。（資料照）"
        ));
        assert!(!is_finished("2026/12/2 03:00"));
        assert!(!is_finished(""));
    }

    #[test]
    fn chinese_punctuation_splits_and_keeps_its_terminator() {
        assert_eq!(
            split("你好。今天天氣很好！你覺得呢？"),
            ["你好。", "今天天氣很好！", "你覺得呢？"]
        );
    }

    #[test]
    fn western_punctuation_splits_too() {
        assert_eq!(
            split("Hello. Is it warm? Yes; quite so…"),
            ["Hello.", "Is it warm?", "Yes;", "quite so…"]
        );
    }

    #[test]
    fn a_decimal_point_does_not_end_a_sentence() {
        assert_eq!(
            split("利率上調1.5%。It was 3. Then 4.25 more."),
            ["利率上調1.5%。", "It was 3.", "Then 4.25 more."]
        );
    }

    #[test]
    fn a_closing_quote_stays_with_the_sentence_it_closes() {
        assert_eq!(
            split("「日本人來了！日本人來了！」\n母親們哄著孩子。"),
            ["「日本人來了！", "日本人來了！」", "母親們哄著孩子。"]
        );
        assert_eq!(
            split("他說：「好。」『走吧！』"),
            ["他說：「好。」", "『走吧！』"]
        );
        assert_eq!(
            split("(Fine.) He said \"yes.\" Then"),
            ["(Fine.)", "He said \"yes.\"", "Then"]
        );
    }

    #[test]
    fn a_run_of_end_marks_is_one_end() {
        assert_eq!(
            split("什麼？！真的……好吧。"),
            ["什麼？！", "真的……", "好吧。"]
        );
        assert_eq!(split("Really?! Yes..."), ["Really?!", "Yes..."]);
    }

    #[test]
    fn a_closer_on_the_next_line_is_not_carried_back() {
        assert_eq!(split("好。\n」"), ["好。", "」"]);
    }

    #[test]
    fn newlines_split_and_blank_lines_vanish() {
        assert_eq!(
            split("床前明月光\n\n疑是地上霜\n"),
            ["床前明月光", "疑是地上霜"]
        );
    }

    #[test]
    fn a_trailing_fragment_is_kept() {
        assert_eq!(split("沒有標點"), ["沒有標點"]);
    }

    #[test]
    fn nothing_but_whitespace_yields_nothing() {
        assert_eq!(
            split_sentences("  \n\n  "),
            [] as [std::ops::Range<usize>; 0]
        );
        assert_eq!(split_sentences(""), [] as [std::ops::Range<usize>; 0]);
    }

    #[test]
    fn a_span_covers_the_trimmed_sentence_where_it_sits() {
        let text = "  你好。 世界！";
        assert_eq!(split_sentences(text), [2..11, 12..21]);
        assert_eq!(&text[2..11], "你好。");
        assert_eq!(&text[12..21], "世界！");
    }
}
