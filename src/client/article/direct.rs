//! Text a list item holds beside a block of its own - the line above a
//! nested list, say - set as a paragraph, since a block is read from an
//! element holding no other.

use std::sync::LazyLock;

use dom_query::{Matcher, NodeRef};

use super::{BLOCKS, holds, matcher};

/// What ends a run of bare text: what a paragraph cannot hold, since the
/// paragraph would end there when the copy is read.
static APART: LazyLock<Matcher> = LazyLock::new(|| {
    matcher(
        "address, article, aside, blockquote, center, details, dialog, dir, div, dl, fieldset, \
         figcaption, figure, footer, form, h1, h2, h3, h4, h5, h6, header, hgroup, hr, li, main, \
         menu, nav, ol, p, pre, search, section, summary, table, ul",
    )
});

/// Sets each run of bare text in a list item that holds a block in a
/// paragraph of its own, where the run stood. A quotation is left as it is:
/// what stands bare in one is its credit more often than its words.
pub(super) fn wrap(root: &NodeRef) {
    let holders: Vec<_> = root
        .descendants_it()
        .filter(|node| node.has_name("li") && holds(node, &BLOCKS))
        .collect();
    for holder in holders {
        // Collected first: the tree cannot change under an open walk of it.
        let children: Vec<_> = holder.children_it(false).collect();
        for run in children.split(|child| child.is_match(&APART) || holds(child, &APART)) {
            if run.iter().all(|node| node.text().trim().is_empty()) {
                continue;
            }
            let paragraph = root.tree.new_element("p");
            run[0].insert_before(&paragraph);
            for node in run {
                paragraph.append_child(node);
            }
        }
    }
}

#[cfg(test)]
mod tests;
