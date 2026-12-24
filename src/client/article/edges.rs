//! What a site sets around an article rather than in it - datelines,
//! bylines, reading times, app and donation lines - found at the article's
//! two ends by its shape alone: short, and finishing no sentence.

use crate::reader::{BlockKind, is_finished};
use dom_query::NodeRef;

use super::{block_nodes, kind_of};

/// The characters under which an unfinished block at an end is the site's.
const EDGE_LIMIT: usize = 50;

/// Takes the site's lines off both ends of the article under `root`, unless
/// they are all it holds. A heading at the start has the article after it,
/// so it stays, and the lines a site sets between it and the article go; at
/// the end it has nothing after it, so it goes.
pub(super) fn trim(root: &NodeRef) {
    let blocks: Vec<_> = block_nodes(root).collect();
    let is_heading = |node: &NodeRef| matches!(kind_of(node), BlockKind::Heading(_));
    let is_around = |(node, text): &&(NodeRef, String)| is_heading(node) || is_site_line(text);
    let lead = blocks.iter().take_while(is_around).count();
    let tail = blocks[lead..].iter().rev().take_while(is_around).count();
    if lead + tail == blocks.len() {
        return;
    }
    let trailing = blocks.len() - tail;
    let leading = blocks[..lead].iter().filter(|(node, _)| !is_heading(node));
    for (node, _) in leading.chain(&blocks[trailing..]) {
        node.remove_from_parent();
    }
}

/// Whether `text` reads as a site's line: short, and finishing no sentence.
fn is_site_line(text: &str) -> bool {
    text.chars().count() < EDGE_LIMIT && !is_finished(text)
}

#[cfg(test)]
mod tests;
