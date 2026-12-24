//! Teasers: a block that is nothing but a link to another page and no full
//! sentence - a story's headline set between an article's paragraphs or listed
//! at either end, or a source named under it.
//! It leaves the text, and its link stays for the list of links.

use crate::reader::BlockKind;
use dom_query::NodeRef;

use super::links::{LINKS, base_of, elsewhere};
use super::{block_nodes, kind_of};

/// What a wholly linked block that is the article's own sentence holds, and a
/// headline, which may end in a question or an exclamation, does not.
const FULL_STOP: char = '。';

/// What a teaser is renamed to: no block, so the text walk passes it by.
const NOT_A_BLOCK: &str = "div";

/// Takes the teasers under `root`, the article at `page`, out of its text,
/// unless they are all it holds. A teaser inside another block leaves that
/// block holding nothing but it, so the next pass takes that block too.
pub(super) fn demote(root: &NodeRef, page: &str) {
    let base = base_of(page);
    loop {
        let blocks: Vec<_> = block_nodes(root).collect();
        let teasers: Vec<_> = (blocks.iter())
            .filter(|(node, text)| is_teaser(node, text, base.as_ref()))
            .collect();
        if teasers.is_empty() || teasers.len() == blocks.len() {
            return;
        }
        for (node, _) in teasers {
            node.rename(NOT_A_BLOCK);
        }
    }
}

/// Whether the block `node`, reading `text`, is a teaser: no heading, no full
/// sentence, and every word of it inside links to other pages - links it
/// holds, or one it sits in, as a story's card is.
fn is_teaser(node: &NodeRef, text: &str, base: Option<&url::Url>) -> bool {
    if matches!(kind_of(node), BlockKind::Heading(_)) || text.contains(FULL_STOP) {
        return false;
    }
    let is_link_away = |link: &NodeRef| link.is_match(&LINKS) && elsewhere(link, base).is_some();
    if node.ancestors_it(None).any(|above| is_link_away(&above)) {
        return true;
    }
    let linked: String = (node.descendants_it())
        .filter(is_link_away)
        .map(|link| unspaced(&link.text()))
        .collect();
    unspaced(text) == linked
}

fn unspaced(text: &str) -> String {
    text.split_whitespace().collect()
}

#[cfg(test)]
mod tests;
