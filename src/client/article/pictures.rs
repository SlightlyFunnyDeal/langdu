//! What a site sets around a picture outside any `<figure>`: the caption
//! under it, and where a gallery has got to.

use dom_query::NodeRef;

use super::links::{LINKS, PICTURES};
use super::{BlockKind, block_nodes, collapsed, drop_blocks, holds, kind_of};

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
