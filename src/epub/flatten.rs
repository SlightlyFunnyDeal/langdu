//! What a chapter's markup means: which tags are blocks, which are skipped,
//! and what an entity stands for.
//!
//! Forgiving by construction: end tags are not checked against their
//! openers, an unknown tag is passed through for its text, and a stream that
//! breaks midway keeps what came before it. A community conversion is
//! ragged, and a novel is worth more than the paragraph a stray tag sits in.

use crate::reader::BlockKind;
use quick_xml::events::{BytesStart, Event};

use crate::epub::blocks::{Blocks, Flattened};
use crate::epub::tags::{
    ATTRIBUTE_ALT, ATTRIBUTE_ID, ATTRIBUTE_SOURCE, SKIPPED_TAGS, TAG_BREAK, TAG_IMAGE,
    TAG_PREFORMATTED, TAG_QUOTE, TAG_RULE, attribute, block_kind, forgiving, resolved, tag_of,
};

/// How many breaks in a row end the block rather than lengthen it.
///
/// Hand-written and converted markup often carries no paragraph element at
/// all: a whole chapter sits in one `<div>` with a single break between its
/// lines and two between its paragraphs, which is what a browser renders as
/// a gap. One break is a line, two are a paragraph.
const BREAKS_ENDING_A_BLOCK: usize = 2;

/// Flattens one chapter's XHTML.
pub(crate) fn flatten(xhtml: &str) -> Flattened {
    let mut reader = forgiving(xhtml);
    let mut flattener = Flattener::default();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                flattener.open(&tag_of(element.local_name()), &element);
            }
            Ok(Event::Empty(element)) => {
                flattener.empty(&tag_of(element.local_name()), &element);
            }
            Ok(Event::End(element)) => flattener.close(&tag_of(element.local_name())),
            Ok(Event::Text(raw)) => flattener.write(&raw.html_content()),
            Ok(Event::GeneralRef(reference)) => flattener.write(&resolved(&reference)),
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    flattener.blocks.finish()
}

#[derive(Default)]
struct Flattener {
    blocks: Blocks,
    /// Quotations nest, so this counts; `<pre>` does not, so that does not.
    quoting: usize,
    preformatted: bool,
    breaks: usize,
    skipping: Option<(String, usize)>,
}

impl Flattener {
    fn open(&mut self, tag: &str, element: &BytesStart) {
        if let Some((skipped, depth)) = &mut self.skipping {
            *depth += usize::from(skipped == tag);
            return;
        }
        if SKIPPED_TAGS.contains(&tag) {
            self.close_block();
            self.skipping = Some((tag.to_owned(), 1));
            return;
        }
        match tag {
            TAG_QUOTE => {
                self.quoting += 1;
                self.open_block(BlockKind::Quote);
            }
            TAG_PREFORMATTED => {
                self.preformatted = true;
                self.open_block(self.running_kind());
            }
            _ => self.lay_out(tag, element),
        }
        // After the tag has opened what it opens, so an id on a block
        // stands before that block rather than after the one before it.
        self.note_anchor(element);
    }

    /// An element written as empty holds nothing, so it opens no block; what
    /// it may still be is a break, a rule, or a picture.
    fn empty(&mut self, tag: &str, element: &BytesStart) {
        if self.skipping.is_some() {
            return;
        }
        self.lay_out(tag, element);
        self.note_anchor(element);
    }

    fn lay_out(&mut self, tag: &str, element: &BytesStart) {
        match tag {
            TAG_BREAK => self.break_line(),
            TAG_RULE => self.mark(BlockKind::Rule),
            TAG_IMAGE => self.mark(BlockKind::Image {
                href: attribute(element, ATTRIBUTE_SOURCE),
                alt: attribute(element, ATTRIBUTE_ALT),
            }),
            _ => {
                if let Some(kind) = block_kind(tag, self.quoting > 0) {
                    self.open_block(kind);
                }
            }
        }
    }

    fn close(&mut self, tag: &str) {
        if let Some((skipped, depth)) = &mut self.skipping {
            if skipped == tag {
                *depth -= 1;
                if *depth == 0 {
                    self.skipping = None;
                }
            }
            return;
        }
        match tag {
            TAG_QUOTE => {
                self.quoting = self.quoting.saturating_sub(1);
                self.close_block();
            }
            TAG_PREFORMATTED => {
                self.preformatted = false;
                self.close_block();
            }
            _ => {
                if block_kind(tag, false).is_some() {
                    self.close_block();
                }
            }
        }
    }

    /// Text outside every block tag still belongs to the book, so it opens a
    /// paragraph of its own rather than being dropped.
    fn write(&mut self, raw: &str) {
        if self.skipping.is_some() {
            return;
        }
        if !self.blocks.is_open() {
            if raw.trim().is_empty() {
                return;
            }
            self.open_block(self.running_kind());
        }
        if !raw.trim().is_empty() {
            self.breaks = 0;
        }
        self.blocks.write(raw, self.preformatted);
    }

    /// A run of breaks ends the block rather than lengthening it, which is
    /// how markup with no paragraph element of its own says "new paragraph".
    fn break_line(&mut self) {
        if !self.blocks.is_open() {
            return;
        }
        self.breaks += 1;
        if self.breaks >= BREAKS_ENDING_A_BLOCK {
            self.close_block();
            return;
        }
        self.blocks.break_line();
    }

    fn open_block(&mut self, kind: BlockKind) {
        self.breaks = 0;
        self.blocks.open(kind);
    }

    fn close_block(&mut self) {
        self.breaks = 0;
        self.blocks.close();
    }

    fn mark(&mut self, kind: BlockKind) {
        self.breaks = 0;
        self.blocks.mark(kind);
    }

    const fn running_kind(&self) -> BlockKind {
        if self.quoting > 0 {
            BlockKind::Quote
        } else {
            BlockKind::Paragraph
        }
    }

    fn note_anchor(&mut self, element: &BytesStart) {
        let id = attribute(element, ATTRIBUTE_ID);
        if !id.is_empty() {
            self.blocks.anchor(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::flatten;
    use crate::epub::blocks::Flattened;
    use crate::reader::BlockKind;

    fn laid_out(xhtml: &str) -> Vec<(BlockKind, String)> {
        let flattened = flatten(xhtml);
        flattened
            .blocks
            .iter()
            .map(|block| {
                (
                    block.kind.clone(),
                    flattened.text[block.span.clone()].to_owned(),
                )
            })
            .collect()
    }

    fn text_of(xhtml: &str) -> String {
        flatten(xhtml).text
    }

    /// The invariant every later branch indexes: blocks lie in the text, in
    /// order, and the newline between two of them belongs to neither.
    fn tiles(flattened: &Flattened) {
        let mut previous = 0;
        for block in &flattened.blocks {
            assert!(
                block.span.start >= previous && block.span.end <= flattened.text.len(),
                "{:?} is out of order or out of range",
                block.span
            );
            assert!(
                !flattened.text[block.span.clone()].contains('\n')
                    || matches!(block.kind, BlockKind::Paragraph),
                "a block holds a block separator"
            );
            previous = block.span.end;
        }
    }

    #[test]
    fn a_nested_block_tag_ends_the_block_around_it() {
        assert_eq!(
            laid_out("<body><div>外<p>內</p></div></body>"),
            [
                (BlockKind::Paragraph, "外".to_owned()),
                (BlockKind::Paragraph, "內".to_owned()),
            ]
        );
    }

    #[test]
    fn what_is_not_the_books_text_is_skipped() {
        let xhtml = "<html><head><title>書名</title></head><body>\
            <style>p{color:red}</style><p>正文</p>\
            <script>var x = 1;</script><svg><text>圖</text></svg></body></html>";

        assert_eq!(laid_out(xhtml), [(BlockKind::Paragraph, "正文".to_owned())]);
    }

    /// Chinese is written without spaces, so a run put back together across
    /// an inline tag must not gain one; English across a real space must.
    #[test]
    fn whitespace_is_kept_where_the_markup_had_it_and_nowhere_else() {
        assert_eq!(text_of("<p>你<em>好</em>世界</p>"), "你好世界");
        assert_eq!(text_of("<p>one <em>two</em> three</p>"), "one two three");
        assert_eq!(text_of("<p>　　上海為了\n</p>"), "上海為了");
        assert_eq!(text_of("<p>a  \n\t  b</p>"), "a b");
    }

    #[test]
    fn preformatted_text_keeps_its_own_spacing() {
        assert_eq!(text_of("<pre>  一\n  二  </pre>"), "一\n  二");
    }

    /// Verse is a paragraph of several lines, and the splitter cuts on the
    /// newline, so a `<br>` reads line by line as pasted verse does.
    #[test]
    fn a_break_ends_a_line_without_ending_the_block() {
        assert_eq!(
            laid_out("<p>床前明月光<br/>疑是地上霜</p>"),
            [(BlockKind::Paragraph, "床前明月光\n疑是地上霜".to_owned())]
        );
    }

    /// Converted books often carry no paragraph element at all: the book
    /// this was checked against holds a whole chapter in one `<div>` with a
    /// single break between its lines and two between its paragraphs. One
    /// break is a line; two are a new block.
    #[test]
    fn two_breaks_in_a_row_end_the_block() {
        assert_eq!(
            laid_out("<div>一<br/>續<br/><br/>二<br/><br/><br/>三</div>"),
            [
                (BlockKind::Paragraph, "一\n續".to_owned()),
                (BlockKind::Paragraph, "二".to_owned()),
                (BlockKind::Paragraph, "三".to_owned()),
            ]
        );
    }

    /// Whitespace between two breaks is what the markup renders as nothing,
    /// so it must not make them read as one break each.
    #[test]
    fn whitespace_between_two_breaks_does_not_separate_them() {
        assert_eq!(
            laid_out("<div>一<br/>\n  <br/>\n二</div>"),
            [
                (BlockKind::Paragraph, "一".to_owned()),
                (BlockKind::Paragraph, "二".to_owned()),
            ]
        );
    }

    #[test]
    fn a_block_that_gathers_no_text_is_dropped() {
        assert_eq!(
            laid_out("<p>一</p><p></p><p>  </p><p>二</p>"),
            [
                (BlockKind::Paragraph, "一".to_owned()),
                (BlockKind::Paragraph, "二".to_owned()),
            ]
        );
    }

    #[test]
    fn a_rule_and_a_picture_are_blocks_that_hold_no_text() {
        let flattened = flatten("<p>一</p><hr/><img src=\"p/x.jpg\" alt=\"畫\"/><p>二</p>");

        let kinds: Vec<&BlockKind> = flattened.blocks.iter().map(|block| &block.kind).collect();
        assert_eq!(
            kinds,
            [
                &BlockKind::Paragraph,
                &BlockKind::Rule,
                &BlockKind::Image {
                    href: "p/x.jpg".to_owned(),
                    alt: "畫".to_owned(),
                },
                &BlockKind::Paragraph,
            ]
        );
        assert!(flattened.blocks[1].span.is_empty());
        assert!(flattened.blocks[2].span.is_empty());
        assert_eq!(flattened.text, "一\n二");
        tiles(&flattened);
    }

    #[test]
    fn a_heading_keeps_the_level_its_tag_named() {
        assert_eq!(
            laid_out("<h1>第一章</h1><h3>其一</h3><p>正文</p>"),
            [
                (BlockKind::Heading(1), "第一章".to_owned()),
                (BlockKind::Heading(3), "其一".to_owned()),
                (BlockKind::Paragraph, "正文".to_owned()),
            ]
        );
    }

    /// A heading inside a quotation is still a heading; everything else it
    /// holds is quoted, whether or not a paragraph wraps it.
    #[test]
    fn a_quotation_marks_what_it_holds() {
        assert_eq!(
            laid_out("<blockquote>裸<p>段</p><h2>題</h2></blockquote><p>之後</p>"),
            [
                (BlockKind::Quote, "裸".to_owned()),
                (BlockKind::Quote, "段".to_owned()),
                (BlockKind::Heading(2), "題".to_owned()),
                (BlockKind::Paragraph, "之後".to_owned()),
            ]
        );
    }

    /// What a table of contents entry naming a fragment resolves to. The
    /// book the design was checked against packs a whole novel into one
    /// spine file and cuts it up this way.
    #[test]
    fn an_id_anchors_the_text_that_follows_it() {
        let flattened =
            flatten("<p>前言</p><div id=\"ch1\"><p>第一章</p></div><p id=\"end\">末</p>");

        assert_eq!(
            flattened.anchors,
            [("ch1".to_owned(), 7), ("end".to_owned(), 17)]
        );
        assert_eq!(&flattened.text[7..], "第一章\n末");
    }

    /// An id inside a block stands before its own text rather than before
    /// the block. A converted book holding a whole chapter in one element
    /// has every contents entry inside a block, so resolving them all to
    /// the block would land them all on the same word.
    #[test]
    fn an_id_inside_a_block_anchors_the_text_it_stands_before() {
        let flattened = flatten("<p>第一句。<span id=\"s2\">第二句。</span></p>");

        assert_eq!(flattened.anchors, [("s2".to_owned(), 12)]);
        assert_eq!(&flattened.text[12..], "第二句。");
    }

    /// An id on a block stands before that block's first byte, not after
    /// whatever the block before it gathered.
    #[test]
    fn an_id_on_a_block_anchors_that_block() {
        let flattened = flatten("<p>前一段</p><p id=\"next\">後一段</p>");

        assert_eq!(flattened.anchors, [("next".to_owned(), 10)]);
        assert_eq!(&flattened.text[10..], "後一段");
    }

    /// The text a block gathers is trimmed as it is placed, which moves
    /// every byte an id was recorded against. Preformatted text is what
    /// keeps leading whitespace long enough for the trim to move it.
    #[test]
    fn an_id_survives_the_trim_that_places_its_block() {
        let flattened = flatten("<pre>  甲<span id=\"b\">乙</span>  </pre>");

        assert_eq!(flattened.text, "甲乙");
        assert_eq!(flattened.anchors, [("b".to_owned(), 3)]);
        assert_eq!(&flattened.text[3..], "乙");
    }

    /// A block that gathers no text is dropped, so an id inside it cannot
    /// keep an offset into text that was never placed.
    #[test]
    fn an_id_in_a_dropped_block_lands_on_what_follows_it() {
        let flattened = flatten("<p>正文</p><p>   <span id=\"empty\">  </span></p><p>之後</p>");

        assert_eq!(flattened.anchors, [("empty".to_owned(), 7)]);
        assert_eq!(&flattened.text[7..], "之後");
    }

    /// An id is noted after its own tag has laid out whatever it lays out,
    /// so a rule written as an empty element and one written with an end
    /// tag anchor the same byte. A crate that does not hold end tags to
    /// their openers must not answer differently for the two spellings.
    #[test]
    fn a_text_free_block_anchors_alike_however_it_is_written() {
        let empty = flatten("<p>之前</p><hr id=\"break\"/><p>之後</p>");
        let closed = flatten("<p>之前</p><hr id=\"break\"></hr><p>之後</p>");

        assert_eq!(empty.anchors, closed.anchors);
        assert_eq!(empty.anchors, [("break".to_owned(), 7)]);
        assert_eq!(&empty.text[7..], "之後");
    }

    /// An id on nothing at all still resolves, since a table of contents
    /// may name the end of a file.
    #[test]
    fn an_id_with_no_text_after_it_lands_at_the_end() {
        let flattened = flatten("<p>正文</p><div id=\"tail\"></div>");

        assert_eq!(flattened.anchors, [("tail".to_owned(), 6)]);
        assert_eq!(flattened.text.len(), 6);
    }

    #[test]
    fn an_entity_is_resolved() {
        assert_eq!(text_of("<p>a &amp; b &#31532;</p>"), "a & b 第");
    }

    /// One ragged file in a community conversion must not cost a reader the
    /// novel, so what was flattened before the break is kept.
    #[test]
    fn a_stream_that_breaks_keeps_what_came_before_it() {
        let flattened = flatten("<p>好的一段</p><p>另一段</p><!-- 沒有結尾");

        assert_eq!(
            flattened
                .blocks
                .iter()
                .map(|block| flattened.text[block.span.clone()].to_owned())
                .collect::<Vec<String>>(),
            ["好的一段", "另一段"]
        );
        tiles(&flattened);
    }

    #[test]
    fn blocks_tile_the_text_in_order() {
        tiles(&flatten(
            "<html><head><title>t</title></head><body><h1 id=\"a\">題</h1>\
             <p>一<br/>二</p><blockquote><p>引</p></blockquote><hr/>\
             <img src=\"x.png\" alt=\"\"/><div>末</div></body></html>",
        ));
    }
}
