//! An article's pictures: those its copy carries, and what a site sets around
//! one outside any `<figure>` - the caption under it, and where a gallery has
//! got to.

use std::io::Cursor;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use crate::reader::Image;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use dom_query::{Matcher, NodeRef};
use image::{ImageFormat, ImageReader};

use super::links::{LINKS, PICTURES};
use super::{BlockKind, block_nodes, collapsed, drop_blocks, holds, kind_of, matcher};

pub(super) static IMAGES: LazyLock<Matcher> = LazyLock::new(|| matcher("img"));

/// Where a site keeps the address of a picture it loads late.
const LATE: [&str; 3] = ["data-src", "data-original", "data-lazy-src"];

/// What the address of a picture starts with where it is the picture itself,
/// and what its bytes come after.
const CARRIED: &str = "data:";
const BYTES: &str = ";base64,";

/// The pixels a picture of an article's own has, on its short side and on its
/// long one: fewer, and it is a mark of the site's or an author's face. More,
/// and it takes too much memory to draw.
const SHORT_SIDE: RangeInclusive<u32> = 100..=8192;
const LONG_SIDE: RangeInclusive<u32> = 200..=8192;

/// The picture `node` is and carries in its own address, called `number` in
/// the book.
pub(super) fn carried(node: &NodeRef, number: usize) -> Option<Image> {
    if !node.is_match(&IMAGES) {
        return None;
    }
    let source = node.attr("src")?;
    let (_, bytes) = source.strip_prefix(CARRIED)?.split_once(BYTES)?;
    let bytes = STANDARD.decode(bytes).ok()?;
    let format = format_of(&bytes)?;
    Some(Image {
        href: format!("{number}.{}", format.extensions_str()[0]),
        media_type: format.to_mime_type().to_owned(),
        bytes,
    })
}

/// The format of the picture `bytes` hold, if it is one that is drawn and as
/// large as an article's own are. Only its header is read.
pub(super) fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    let (width, height) = reader.into_dimensions().ok()?;
    let is_large =
        SHORT_SIDE.contains(&width.min(height)) && LONG_SIDE.contains(&width.max(height));
    is_large.then_some(format)
}

/// Gives each picture under `root` that loads late its own address, in place
/// of what stands in for it. It has to run before readability, which leaves
/// out a picture with none.
pub(super) fn bring_in_late(root: &NodeRef) {
    // Collected first: the tree cannot change under an open walk of it.
    let pictures: Vec<_> = (root.descendants_it())
        .filter(|node| node.is_match(&IMAGES))
        .collect();
    for picture in pictures {
        let late = LATE.iter().find_map(|name| picture.attr(name));
        if let Some(address) = late.filter(|address| !address.trim().is_empty()) {
            picture.set_attr("src", &address);
        }
    }
}

/// Takes the captions under `root` out of the page. It has to run before
/// readability, which leaves out a picture that loads late, and with it what
/// tells its caption.
pub(super) fn drop_captions(root: &NodeRef) {
    drop_blocks(root, is_caption);
}

/// Takes the galleries' counts under `root` out of the article. It has to run
/// after readability, which makes a block of a count.
pub(super) fn drop_counts(root: &NodeRef) {
    drop_blocks(root, is_count);
}

/// Whether the block `node`, reading `text`, is a picture's caption: word for
/// word what the picture is said to show, and alone with it. An article whose
/// picture is said to show its opening line keeps the line, and a story's
/// card, its picture and its headline in a link, keeps its link.
fn is_caption(node: &NodeRef, text: &str) -> bool {
    if matches!(kind_of(node), BlockKind::Heading(_)) || is_linked(node) {
        return false;
    }
    let shows = |around: &NodeRef| {
        around
            .descendants_it()
            .filter(|below| below.is_match(&PICTURES))
            .filter_map(|picture| picture.attr("alt"))
            .any(|alt| collapsed(&alt) == text)
    };
    let is_alone = |around: &NodeRef| block_nodes(around).nth(1).is_none();
    shows(node)
        || node
            .parent()
            .is_some_and(|around| is_alone(&around) && shows(&around))
}

/// Whether `node` holds a link or sits in one.
fn is_linked(node: &NodeRef) -> bool {
    holds(node, &LINKS) || node.ancestors_it(None).any(|above| above.is_match(&LINKS))
}

/// Whether the block `node`, reading `text`, is a gallery's count, the picture
/// shown and how many there are: bare numbers, each in an element of its own.
fn is_count(node: &NodeRef, text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit()) && node.element_children().len() > 1
}

#[cfg(test)]
mod tests;
