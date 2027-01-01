//! A web page opened as a text: fetched, its article found by readability's
//! rules, and laid out as the headings and paragraphs it was written in.
//!
//! The HTML goes in and a `Book` comes out, with the fetch kept apart, so
//! this lifts into a library unchanged.

mod charset;
mod copy;
mod direct;
mod edges;
mod fetching;
mod links;
pub(crate) mod open_sites;
mod pictures;
mod teasers;
#[cfg(test)]
mod tests;
pub(crate) mod web;
mod wording;

pub use copy::{head_of, read_kept};
pub use fetching::LONGEST_KEPT;
pub use web::Web;

use std::sync::LazyLock;

use crate::common::text::LANGUAGE;
use crate::reader::{Block, BlockKind, Book, Chapter, Image};
use dom_query::{Matcher, NodeRef};
use dom_smoothie::{Readability, ReadabilityError};
use rust_i18n::t;
use url::Url;

/// What a name has to start with to be a page rather than a file.
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// What a page's own language tag has to start with for the book to keep
/// it, rather than taking the reader's default.
const CHINESE: &str = "zh";

/// The elements a block is made from.
static BLOCKS: LazyLock<Matcher> =
    LazyLock::new(|| matcher("h1, h2, h3, h4, h5, h6, p, li, blockquote"));

/// What sits under a picture or its caption rather than in the article.
static CAPTIONED: LazyLock<Matcher> = LazyLock::new(|| matcher("figure *, figcaption *"));

/// What is set apart as a quotation, or sits inside one.
static QUOTED: LazyLock<Matcher> = LazyLock::new(|| matcher("blockquote, blockquote *"));

/// The note a site sets on a term in the middle of a sentence and shows when
/// the term is clicked.
static NOTES: LazyLock<Matcher> = LazyLock::new(|| matcher("abbr[title] div"));

/// What a drawing is called in its own markup, which a browser never draws.
static DRAWING_TITLES: LazyLock<Matcher> = LazyLock::new(|| matcher("svg title"));

/// What a host is often prefixed with, and called without.
const WWW: &str = "www.";

/// The level the headline is set at when it is put back.
const HEADLINE: u8 = 1;

/// What a page's title sets the site's name apart from the headline with.
const TITLE_SEPARATORS: [&str; 5] = [" - ", " | ", "｜", " – ", " — "];

/// The title `MediaWiki` writes over each of its pages, in the script the page
/// was asked for in. What else names the page is in the script it was written
/// in, or has the site's name beside it.
static WIKI_TITLE: LazyLock<Matcher> = LazyLock::new(|| matcher("h1#firstHeading"));

/// Whether what the reader named is a page rather than a file.
#[must_use]
pub fn is_url(named: &str) -> bool {
    SCHEMES.iter().any(|scheme| named.starts_with(scheme))
}

/// A page's article: the book read, and the copy it was read from.
#[derive(Debug, Clone)]
pub struct Page {
    /// The article as a book of one chapter.
    pub book: Book,
    /// The article as it is kept, which [`read_kept`] reads back to `book`.
    pub html: String,
}

/// The article in a page: the copy kept of it, its notes on terms and the
/// site's own lines left out and its teasers out of its text, and the book
/// read out of that copy - so a copy read again later is the same book, place
/// and all.
///
/// # Errors
///
/// Readability found no article, or the article held no text.
pub fn article(html: &str, url: &str) -> Result<Page, String> {
    let not_found = |error: ReadabilityError| {
        t!("article.not-found-because", url = url, error = error).into_owned()
    };
    let page = Readability::new(html, Some(url), None).map_err(not_found)?;
    // Readability makes a paragraph of a note, and one paragraph inside
    // another ends it when the copy is read: the sentence would stop there.
    page.doc.select_matcher(&NOTES).remove();
    // Read as text it is a line of its own, and as a title part of the book's.
    page.doc.select_matcher(&DRAWING_TITLES).remove();
    let wiki_title = collapsed(&page.doc.select_single_matcher(&WIKI_TITLE).text());
    pictures::drop_captions(&page.doc.root());
    pictures::bring_in_late(&page.doc.root());
    // Readability reads the time only as a property, and BBC sends a name.
    let named = format!(r#"meta[name="{}"]"#, copy::PUBLISHED);
    page.doc
        .select(&named)
        .set_attr("property", copy::PUBLISHED);
    let found = page.extract().map_err(not_found)?;
    // First, so the passes after it see a list item's own line as a block.
    direct::wrap(&found.root());
    // Before the trim, which stops at a line that is long or finished.
    wording::drop(&found.root());
    pictures::drop_counts(&found.root());
    // Before the trim, so stories listed at either end keep their links
    // rather than going with the site's lines there.
    teasers::demote(&found.root(), url);
    edges::trim(&found.root());
    let title = if wiki_title.is_empty() {
        headline_of(&found.metadata.title)
    } else {
        wiki_title
    };
    let kept = copy::written(&found, &title, url);
    let book = read_kept(&kept)?;
    Ok(Page { book, html: kept })
}

/// A selector written here, which parses by construction.
fn matcher(selector: &str) -> Matcher {
    Matcher::new(selector).unwrap_or_else(|_| unreachable!("{selector} is a valid selector"))
}

/// The blocks under `content` in the order they read, each with its text, and
/// the pictures among them, which have none.
///
/// An element holding another one is skipped for the one it holds, so a
/// paragraph inside a quotation or a list item is one block, not two. A
/// byline is readability's to take out, which it does when it finds one.
fn blocks_of(content: &NodeRef) -> (Vec<(BlockKind, String)>, Vec<Image>) {
    let mut images = Vec::new();
    let mut blocks = Vec::new();
    for node in content.descendants_it() {
        if let Some(text) = block_text(&node) {
            blocks.push((kind_of(&node), text));
        } else if let Some(image) = pictures::carried(&node, images.len() + 1) {
            let href = image.href.clone();
            let alt = collapsed(&node.attr_or("alt", ""));
            images.push(image);
            blocks.push((BlockKind::Image { href, alt }, String::new()));
        }
    }
    // A heading with no text after it is the site's own links, not the
    // article's, and so is a picture under it.
    let is_heading = |(kind, _): &(BlockKind, _)| matches!(kind, BlockKind::Heading(_));
    let is_text = |block: &(BlockKind, _)| !is_heading(block) && !is_picture(&block.0);
    let read = blocks.iter().rposition(is_text).map_or(0, |at| at + 1);
    let after = blocks[read..].iter().position(is_heading);
    blocks.truncate(after.map_or(blocks.len(), |after| read + after));
    if read == 0 {
        blocks.clear();
    }
    images.truncate(blocks.iter().filter(|(kind, _)| is_picture(kind)).count());
    (blocks, images)
}

const fn is_picture(kind: &BlockKind) -> bool {
    matches!(kind, BlockKind::Image { .. })
}

/// The elements under `content` a block is read from, in the order they
/// read, each with its text; an element with no text is no block.
fn block_nodes<'a>(content: &NodeRef<'a>) -> impl Iterator<Item = (NodeRef<'a>, String)> {
    content
        .descendants_it()
        .filter_map(|node| block_text(&node).map(|text| (node, text)))
}

/// The text of `node` where a block is read from it.
fn block_text(node: &NodeRef) -> Option<String> {
    if !node.is_match(&BLOCKS) || !is_article_text(node) {
        return None;
    }
    Some(collapsed(&node.text())).filter(|text| !text.is_empty())
}

/// Takes the blocks under `root` that are the site's out of the article, unless
/// they are all it holds.
fn drop_blocks(root: &NodeRef, is_sites: impl Fn(&NodeRef, &str) -> bool) {
    let (dropped, kept): (Vec<_>, Vec<_>) =
        block_nodes(root).partition(|(node, text)| is_sites(node, text));
    if kept.is_empty() {
        return;
    }
    for (node, _) in dropped {
        node.remove_from_parent();
    }
}

/// Whether the element is a block of the article's own text: not under a
/// picture, and holding no block of its own.
fn is_article_text(node: &NodeRef) -> bool {
    !node.is_match(&CAPTIONED) && !holds(node, &BLOCKS)
}

/// Whether an element under `node` is one of `elements`.
fn holds(node: &NodeRef, elements: &Matcher) -> bool {
    node.descendants_it().any(|below| below.is_match(elements))
}

/// What kind of block the element is.
fn kind_of(node: &NodeRef) -> BlockKind {
    let level = node
        .node_name()
        .and_then(|name| name.strip_prefix('h')?.parse::<u8>().ok());
    if let Some(level) = level {
        return BlockKind::Heading(level);
    }
    if node.is_match(&QUOTED) {
        BlockKind::Quote
    } else {
        BlockKind::Paragraph
    }
}

/// The headline out of a page's title, which names the site beside it more
/// often than not: of the parts the separators leave, the one with the most
/// Chinese in it, so the site may come first or last and be spelled in
/// Latin letters.
fn headline_of(title: &str) -> String {
    let headline = TITLE_SEPARATORS
        .iter()
        .fold(vec![title], |parts, separator| {
            parts
                .iter()
                .flat_map(|part| part.split(separator))
                .collect()
        })
        .into_iter()
        // Reversed, so a tie goes to the first part rather than the last.
        .rev()
        .max_by_key(|part| part.chars().filter(|c| !c.is_ascii()).count())
        .unwrap_or(title);
    collapsed(headline)
}

/// The blocks joined by newlines, each span over its own text, and a
/// picture's over none.
fn chapter_of(blocks: impl IntoIterator<Item = (BlockKind, String)>, title: &str) -> Chapter {
    let mut text = String::new();
    let mut laid = Vec::new();
    for (kind, block) in blocks {
        if !text.is_empty() && !is_picture(&kind) {
            text.push('\n');
        }
        let start = text.len();
        text.push_str(&block);
        laid.push(Block {
            kind,
            span: start..text.len(),
        });
    }
    Chapter {
        title: Some(title.to_owned()),
        text,
        blocks: laid,
    }
}

/// The site an address is at, called by its host without `www.`.
#[must_use]
pub fn host_of(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    Some(host.strip_prefix(WWW).unwrap_or(host).to_owned())
}

/// The page's language when it says it is Chinese, the reader's default
/// when it says anything else or nothing.
fn language_of(lang: Option<&str>) -> String {
    lang.filter(|tag| tag.starts_with(CHINESE))
        .unwrap_or(LANGUAGE)
        .to_owned()
}

/// The text with its runs of whitespace gone, as a browser would draw it.
///
/// A run between two ASCII words is one space; a run beside Chinese is
/// nothing, since it is the markup's line breaking rather than the
/// writer's, and a space inside a Chinese sentence is one the voice would
/// pause at.
pub(crate) fn collapsed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        let is_between_ascii = out.chars().next_back().is_some_and(|c| c.is_ascii())
            && word.chars().next().is_some_and(|c| c.is_ascii());
        if is_between_ascii {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}
