//! Grouping word spans into what may be placed as one.
//!
//! Punctuation binds to the side it may not be parted from, which is what
//! keeps a line from beginning with a full stop or ending with an opening
//! bracket without a rule that says so.

use std::ops::Range;

use crate::reader::{Block, BlockKind};

use super::{Sizes, StandIn};

/// What stands on the page for a scene break, which carries no text.
const SCENE_BREAK: &str = "＊";

/// What a picture is drawn as, before whatever the markup says it shows.
const PICTURE: &str = "〔圖〕";

/// Punctuation that may not begin a line, so it is placed with the unit
/// before it.
const CLOSING: &[char] = &[
    '。', '，', '、', '；', '：', '！', '？', '）', '〕', '】', '》', '〉', '」', '』', '”', '’',
    '…', '·', '.', ',', ';', ':', '!', '?', ')', ']', '}',
];

/// Punctuation that may not end a line, so it is placed with the unit after
/// it.
const OPENING: &[char] = &[
    '（', '〔', '【', '《', '〈', '「', '『', '“', '‘', '(', '[', '{',
];

/// A word and the punctuation that may not be parted from it, or a mark
/// standing for a block that carries no words at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unit {
    pub(super) span: Range<usize>,
    /// A newline stood before it, so it starts a line of its own.
    pub(super) breaks: bool,
    /// A space stood before it, drawn only away from a line's start.
    pub(super) spaced: bool,
    /// A blank line before it, which is what sets a heading apart.
    pub(super) opens_apart: bool,
    /// What is drawn in place of its text, for a block that carries none.
    pub(super) stand_in: Option<StandIn<Shown>>,
}

impl Unit {
    pub(super) fn mark(&self) -> Option<&str> {
        self.stand_in.as_ref().and_then(StandIn::mark)
    }

    /// Where in the text its first glyph comes from; nothing for a unit
    /// that stands for a block rather than drawing its bytes.
    pub(super) fn first_byte(&self) -> Option<usize> {
        self.stand_in.is_none().then_some(self.span.start)
    }
}

/// A picture to place: which, and its size as stored, in pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) href: Box<str>,
    pub(super) natural: (u32, u32),
}

/// What a span of the text is, for placement.
enum Piece {
    /// Whitespace: a break opportunity rather than something drawn.
    Blank,
    /// Punctuation that may not begin a line.
    Closing,
    /// Punctuation that may not end a line.
    Opening,
    /// Anything else.
    Word,
}

fn classify(word: &str) -> Piece {
    if word.chars().all(char::is_whitespace) {
        Piece::Blank
    } else if word.chars().all(|glyph| CLOSING.contains(&glyph)) {
        Piece::Closing
    } else if word.chars().all(|glyph| OPENING.contains(&glyph)) {
        Piece::Opening
    } else {
        Piece::Word
    }
}

/// Groups word spans into what may be placed as one.
///
/// Punctuation binds to the side it may not be parted from, which is what
/// keeps a line from beginning with a full stop or ending with an opening
/// bracket without a rule that says so.
pub(super) fn units(
    text: &str,
    words: &[Range<usize>],
    blocks: &[Block],
    sizes: Sizes<'_>,
) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut pending = Pending::default();
    let mut read_to = 0;
    // Whether the unit last pushed is a bracket still owed its word.
    let mut awaits_word = false;

    for span in words {
        pending.absorb(&text[read_to..span.start]);
        read_to = span.end;
        let word = &text[span.clone()];
        match classify(word) {
            Piece::Blank => pending.absorb(word),
            Piece::Closing => match units.last_mut() {
                Some(last) if !pending.breaks && !pending.spaced => last.span.end = span.end,
                _ => {
                    units.push(pending.take(span.clone()));
                    awaits_word = false;
                }
            },
            Piece::Opening => {
                units.push(pending.take(span.clone()));
                awaits_word = true;
            }
            Piece::Word => {
                match units.last_mut() {
                    Some(last) if awaits_word && !pending.breaks && !pending.spaced => {
                        last.span.end = span.end;
                    }
                    _ => units.push(pending.take(span.clone())),
                }
                awaits_word = false;
            }
        }
    }
    laid_out_by_block(units, blocks, sizes)
}

/// What a block says about the units inside it: a heading is set apart by
/// a blank line either side, and a block that carries no words at all is a
/// picture or a mark of its own.
fn laid_out_by_block(units: Vec<Unit>, blocks: &[Block], sizes: Sizes<'_>) -> Vec<Unit> {
    let mut laid: Vec<Unit> = Vec::with_capacity(units.len() + blocks.len());
    let mut units = units.into_iter().peekable();
    let mut after_a_heading = false;
    for block in blocks {
        let stand_in = shown(&block.kind, sizes)
            .map(StandIn::Picture)
            .or_else(|| mark_for(&block.kind).map(StandIn::Mark));
        if stand_in.is_some() {
            laid.push(Unit {
                span: block.span.start..block.span.start,
                breaks: true,
                spaced: false,
                opens_apart: false,
                stand_in,
            });
            after_a_heading = false;
            continue;
        }
        let is_heading = matches!(block.kind, BlockKind::Heading(_));
        let mut opening = true;
        while units
            .peek()
            .is_some_and(|unit| unit.span.start < block.span.end)
        {
            let mut unit = units.next().expect("a unit that was just peeked");
            unit.opens_apart = opening && (is_heading || after_a_heading);
            opening = false;
            laid.push(unit);
        }
        after_a_heading = is_heading;
    }
    // Blocks are what a chapter arrived with rather than a fact about its
    // words, so a text they do not cover still draws the rest of itself.
    laid.extend(units);
    laid
}

/// The picture `kind` names, where it decoded.
fn shown(kind: &BlockKind, sizes: Sizes<'_>) -> Option<Shown> {
    let BlockKind::Image { href, .. } = kind else {
        return None;
    };
    let natural = sizes(href)?;
    Some(Shown {
        href: href.as_str().into(),
        natural,
    })
}

/// What stands on the page for a block that carries no text.
fn mark_for(kind: &BlockKind) -> Option<Box<str>> {
    match kind {
        BlockKind::Rule => Some(SCENE_BREAK.into()),
        BlockKind::Image { alt, .. } => Some(if alt.is_empty() {
            PICTURE.into()
        } else {
            format!("{PICTURE}{alt}").into_boxed_str()
        }),
        BlockKind::Paragraph | BlockKind::Heading(_) | BlockKind::Quote => None,
    }
}

/// What the text between two spans says about where the next one goes.
#[derive(Debug, Default)]
struct Pending {
    pub(super) breaks: bool,
    pub(super) spaced: bool,
}

impl Pending {
    fn absorb(&mut self, gap: &str) {
        self.breaks |= gap.contains('\n');
        self.spaced |= gap.chars().any(char::is_whitespace);
    }

    /// Spends what was pending on a new unit.
    fn take(&mut self, span: Range<usize>) -> Unit {
        let unit = Unit {
            span,
            breaks: self.breaks,
            spaced: self.spaced,
            opens_apart: false,
            stand_in: None,
        };
        *self = Self::default();
        unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(span: Range<usize>) -> Block {
        Block {
            kind: BlockKind::Heading(1),
            span,
        }
    }

    /// A heading is set apart by a line of air either side, which is what
    /// makes it read as a heading rather than as a bold sentence.
    #[test]
    fn a_heading_and_what_follows_it_each_open_with_a_blank_line() {
        let text = "第一章\n今天天氣";
        let words = [0..9, 10..16, 16..22];
        let blocks = [heading(0..9), Block::paragraph(10..22)];

        let laid = units(text, &words, &blocks, &|_| None);

        assert_eq!(laid.len(), 3);
        assert!(laid[0].opens_apart, "the heading");
        assert!(laid[1].opens_apart, "what follows it");
        assert!(!laid[2].opens_apart, "the rest of the paragraph");
    }

    #[test]
    fn a_paragraph_between_two_paragraphs_opens_with_nothing() {
        let text = "今天天氣\n你好世界";
        let words = [0..6, 6..12, 13..19, 19..25];
        let blocks = [Block::paragraph(0..12), Block::paragraph(13..25)];

        let laid = units(text, &words, &blocks, &|_| None);

        assert!(laid.iter().all(|unit| !unit.opens_apart));
    }

    /// A scene break and a picture carry no words at all, so nothing the
    /// segmenter found stands for them: they are placed as marks or they
    /// vanish off the page.
    #[test]
    fn a_block_with_no_text_is_placed_as_a_mark_of_its_own() {
        let text = "今天天氣";
        let words = [0..6, 6..12];
        let blocks = [
            Block::paragraph(0..12),
            Block {
                kind: BlockKind::Rule,
                span: 12..12,
            },
            Block::image(12..12, "cover.jpg", "封面"),
        ];

        let laid = units(text, &words, &blocks, &|_| None);

        assert_eq!(laid[2].mark(), Some("＊"));
        assert!(laid[2].span.is_empty(), "nothing of the text is claimed");
        assert_eq!(laid[3].mark(), Some("〔圖〕封面"));
    }

    #[test]
    fn a_picture_the_markup_says_nothing_about_is_still_a_mark() {
        let blocks = [Block::image(0..0, "plate.jpg", "")];

        let laid = units("", &[], &blocks, &|_| None);

        assert_eq!(laid[0].mark(), Some("〔圖〕"));
    }

    /// Blocks are what a chapter arrived with, not a fact about the words,
    /// so a text they do not cover still draws the rest of itself.
    #[test]
    fn words_past_the_last_block_are_still_placed() {
        let text = "今天天氣";
        let words = [0..6, 6..12];

        let laid = units(text, &words, &[Block::paragraph(0..6)], &|_| None);

        assert_eq!(laid.len(), 2);
    }
}
