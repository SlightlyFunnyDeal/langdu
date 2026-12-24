//! Authoring one chapter's XHTML, which is the flattener run backwards.
//!
//! What comes out has to flatten back to the chapter it was written from,
//! byte for byte, because the sentences of that text are the keys an
//! overlay's audio is found under. Two rules carry that: a line inside a
//! block is a `<br/>`, since a raw newline would collapse to a space where
//! the markup had one; and a block whose text holds whitespace that
//! collapsing would lose is written preformatted, which is the only shape
//! the flattener keeps as it stands.
//!
//! Every sentence is wrapped in a `<span>` of its own, which the flattener
//! passes through for its text while an overlay points at its id.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;

use crate::reader::{BlockKind, Chapter, split_sentences};
use quick_xml::escape::escape;

use crate::epub::tags::DEEPEST_HEADING;

/// What a sentence's `<span>` is called, before its number.
pub(crate) const SENTENCE_ID: &str = "s";

/// One sentence of a chapter, as the overlay has to name it.
pub(crate) struct Spoken {
    /// The id its `<span>` carries.
    pub id: String,
    /// Where it sits in the chapter's text. The sentence itself is that
    /// slice, which is also what the cache is keyed by - kept as a span so
    /// that nothing here copies the book a second time, and so that
    /// whatever points at a sentence points at the one this numbered.
    pub span: Range<usize>,
}

/// A chapter written out.
pub(crate) struct Authored {
    pub xhtml: String,
    pub spoken: Vec<Spoken>,
}

/// Writes `chapter` as one XHTML document, wrapping each of its sentences
/// in a `<span>`.
///
/// `pictures` says where each picture the chapter names is being put in
/// the archive, since a chapter sits a directory down from them and a
/// `src` is read against the document naming it, not against the package.
///
/// `book` is what a chapter that calls itself nothing is headed by: a
/// document with an empty head is one a checker refuses, and the book it
/// belongs to is the truest thing left to call it.
pub(crate) fn author_chapter(
    chapter: &Chapter,
    book: &str,
    language: Option<&str>,
    pictures: &HashMap<String, String>,
) -> Authored {
    let title = escape(chapter.title.as_deref().unwrap_or(book));
    let language =
        language.map_or_else(String::new, |tag| format!(" xml:lang=\"{}\"", escape(tag)));
    let mut xhtml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" \
         xmlns:epub=\"http://www.idpf.org/2007/ops\"{language}>\n\
         <head><title>{title}</title></head>\n\
         <body>\n"
    );
    xhtml.reserve(chapter.text.len() * 2);

    let mut spoken = Vec::new();
    write_blocks(&mut xhtml, chapter, pictures, &mut spoken);
    xhtml.push_str("</body>\n</html>\n");
    Authored { xhtml, spoken }
}

fn write_blocks(
    body: &mut String,
    chapter: &Chapter,
    pictures: &HashMap<String, String>,
    spoken: &mut Vec<Spoken>,
) {
    let sentences = split_sentences(&chapter.text);

    for block in &chapter.blocks {
        match &block.kind {
            BlockKind::Rule => body.push_str("<hr/>\n"),
            BlockKind::Image { href, alt } => {
                let at = pictures.get(href).map_or(href.as_str(), String::as_str);
                let _ = writeln!(
                    body,
                    "<img src=\"{}\" alt=\"{}\"/>",
                    escape(at),
                    escape(alt)
                );
            }
            kind => {
                if block.span.is_empty() {
                    continue;
                }
                let text = &chapter.text[block.span.clone()];
                let verbatim = needs_verbatim(text);
                let (open, close) = wrapping(kind, verbatim);
                body.push_str(open);
                let marking = Marking {
                    text: &chapter.text,
                    block: &block.span,
                    sentences: &sentences,
                    verbatim,
                };
                write_marked(body, &marking, spoken);
                body.push_str(close);
                body.push('\n');
            }
        }
    }
}

/// The tags a block of `kind` is written inside, outermost first.
///
/// A heading is never preformatted: the flattener reads the text of a
/// `<pre>` as running text whatever encloses it, so a heading written that
/// way would come back a paragraph.
fn wrapping(kind: &BlockKind, verbatim: bool) -> (&'static str, &'static str) {
    match kind {
        BlockKind::Heading(level) => match level.clamp(&1, &DEEPEST_HEADING) {
            1 => ("<h1>", "</h1>"),
            2 => ("<h2>", "</h2>"),
            3 => ("<h3>", "</h3>"),
            4 => ("<h4>", "</h4>"),
            5 => ("<h5>", "</h5>"),
            _ => ("<h6>", "</h6>"),
        },
        BlockKind::Quote if verbatim => ("<blockquote><pre>", "</pre></blockquote>"),
        BlockKind::Quote => ("<blockquote><p>", "</p></blockquote>"),
        _ if verbatim => ("<pre>", "</pre>"),
        _ => ("<p>", "</p>"),
    }
}

/// One block being written, and where its sentences are.
struct Marking<'a> {
    text: &'a str,
    block: &'a Range<usize>,
    sentences: &'a [Range<usize>],
    verbatim: bool,
}

/// Writes a block's text with each sentence in it wrapped in a `<span>`.
///
/// The bytes a sentence's span leaves out - the whitespace between two of
/// them - are written as they stand, so that the block's text is what it
/// was however the splitter trimmed.
fn write_marked(body: &mut String, marking: &Marking<'_>, spoken: &mut Vec<Spoken>) {
    let Marking {
        text,
        block,
        sentences,
        verbatim,
    } = *marking;

    // A block's sentences are a run of the sorted spans: refiltering all of
    // them per block is every sentence twice over on a one-block chapter.
    let first = sentences.partition_point(|sentence| sentence.start < block.start);
    let mut at = block.start;
    for sentence in sentences[first..]
        .iter()
        .take_while(|sentence| sentence.end <= block.end)
    {
        write_text(body, &text[at..sentence.start], verbatim);
        let id = format!("{SENTENCE_ID}{}", spoken.len() + 1);
        let _ = write!(body, "<span id=\"{id}\">");
        write_text(body, &text[sentence.clone()], verbatim);
        body.push_str("</span>");
        spoken.push(Spoken {
            id,
            span: sentence.clone(),
        });
        at = sentence.end;
    }
    write_text(body, &text[at..block.end], verbatim);
}

/// Escapes text, turning a line inside a block into the break that is the
/// only thing the flattener reads back as one.
fn write_text(body: &mut String, text: &str, verbatim: bool) {
    if verbatim {
        body.push_str(&escape(text));
        return;
    }
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            body.push_str("<br/>");
        }
        body.push_str(&escape(line));
    }
}

/// Whether collapsing would lose something this text holds.
///
/// Two whitespace characters in a row become one space, and a tab becomes
/// one too, so text holding either is written preformatted instead. Only a
/// `<pre>` the book itself carried can reach here.
fn needs_verbatim(text: &str) -> bool {
    let mut was_space = false;
    for character in text.chars() {
        let is_space = character.is_whitespace();
        if is_space && (was_space || (character != ' ' && character != '\n')) {
            return true;
        }
        was_space = is_space;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::reader::{Block, BlockKind, Chapter};

    use super::{author_chapter, needs_verbatim};
    use crate::epub::flatten::flatten;

    /// Writes a chapter out, reads it back, and asserts it survived: the
    /// text byte for byte, and the blocks it was laid out as.
    /// What a chapter that names itself nothing falls back to.
    const BOOK: &str = "書";

    fn round_trip(chapter: &Chapter) -> Vec<String> {
        let authored = author_chapter(chapter, BOOK, Some("zh-TW"), &HashMap::new());
        let flattened = flatten(&authored.xhtml);

        assert_eq!(flattened.text, chapter.text, "the text");
        assert_eq!(flattened.blocks, chapter.blocks, "the blocks");
        authored
            .spoken
            .into_iter()
            .map(|one| chapter.text[one.span].to_owned())
            .collect()
    }

    fn chapter(text: &str, blocks: Vec<Block>) -> Chapter {
        Chapter {
            title: Some("第一章".to_owned()),
            text: text.to_owned(),
            blocks,
        }
    }

    #[test]
    fn a_paragraph_comes_back_as_it_went_out() {
        let spoken = round_trip(&chapter(
            "今天天氣很好。我們去公園。",
            vec![Block::paragraph(0..39)],
        ));

        assert_eq!(spoken, ["今天天氣很好。", "我們去公園。"]);
    }

    /// Each kind is written as the tag the flattener reads back as that
    /// kind, which is what keeps a heading a heading across the trip.
    #[test]
    fn every_block_kind_survives_the_trip() {
        let text = "序章\n正文一句。\n引用的話。";
        round_trip(&chapter(
            text,
            vec![
                Block {
                    kind: BlockKind::Heading(2),
                    span: 0..6,
                },
                Block::paragraph(7..22),
                Block {
                    kind: BlockKind::Quote,
                    span: 23..38,
                },
            ],
        ));
    }

    /// A block holding no text is placed at the boundary between the two
    /// beside it, so it neither adds a line nor moves one.
    #[test]
    fn a_block_with_no_text_keeps_its_place() {
        round_trip(&chapter(
            "上一段。\n下一段。",
            vec![
                Block::paragraph(0..12),
                Block {
                    kind: BlockKind::Rule,
                    span: 12..12,
                },
                Block::image(12..12, "images/p1.png", "插圖"),
                Block::paragraph(13..25),
            ],
        ));
    }

    /// A raw newline would collapse to a space, so a line inside a block is
    /// written as the break that reads back as one.
    #[test]
    fn a_line_inside_a_block_survives_as_a_break() {
        round_trip(&chapter(
            "白日依山盡\n黃河入海流",
            vec![Block::paragraph(0..31)],
        ));
    }

    /// The characters that would otherwise be markup, and the text that
    /// looks like an entity, both come back as themselves. The splitter
    /// ends a sentence at the entity's own semicolon, which is what a
    /// semicolon means to it wherever it stands.
    #[test]
    fn what_would_be_markup_comes_back_as_text() {
        let spoken = round_trip(&chapter(
            "a < b & c > d, &amp; not an entity.",
            vec![Block::paragraph(0..35)],
        ));

        assert_eq!(spoken, ["a < b & c > d, &amp;", "not an entity."]);
    }

    /// Whitespace a `<p>` would collapse is kept by writing the block
    /// preformatted, which is what the book carried it as.
    #[test]
    fn whitespace_collapsing_would_lose_is_kept() {
        round_trip(&chapter(
            "fn main() {\n    println!(\"hi\");\n}",
            vec![Block::paragraph(0..33)],
        ));

        assert!(needs_verbatim("a  b"));
        assert!(needs_verbatim("a\tb"));
        assert!(needs_verbatim("a\n\nb"));
        assert!(!needs_verbatim("a b\nc"));
    }

    /// A chapter with no heading and no title still writes a document,
    /// headed by the book it belongs to rather than by nothing.
    #[test]
    fn a_chapter_calling_itself_nothing_is_headed_by_its_book() {
        let text = "只有一句話。";
        let mut plain = chapter(text, vec![Block::paragraph(0..18)]);
        plain.title = None;

        round_trip(&plain);
        let authored = author_chapter(&plain, BOOK, Some("zh-TW"), &HashMap::new());

        assert!(
            authored.xhtml.contains(&format!("<title>{BOOK}</title>")),
            "{}",
            authored.xhtml
        );
    }

    /// The head is not the book's text, so what it names is not read back
    /// as a paragraph of the chapter.
    #[test]
    fn the_title_in_the_head_is_not_part_of_the_text() {
        let authored = author_chapter(
            &chapter("正文。", vec![Block::paragraph(0..9)]),
            BOOK,
            Some("zh-TW"),
            &HashMap::new(),
        );

        assert!(authored.xhtml.contains("<title>第一章</title>"));
        assert_eq!(flatten(&authored.xhtml).text, "正文。");
    }
}
