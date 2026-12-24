//! The pages a kept article links to, read out of its body in the order it
//! names them.

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::reader::Link;
use dom_query::{Matcher, NodeRef};
use url::Url;

use super::wording::is_site_link;
use super::{collapsed, is_url, matcher};

/// What a link is read from.
pub(super) static LINKS: LazyLock<Matcher> = LazyLock::new(|| matcher("a[href]"));

/// A picture that says what it shows, which a link made of one is listed as.
pub(super) static PICTURES: LazyLock<Matcher> = LazyLock::new(|| matcher("img[alt]"));

/// The links under `body`, the article at `page`: each resolved against
/// `page` and without its fragment, only those to another page, and each
/// page once, with the first words it was linked by. A link with no words,
/// nor a picture saying what it shows, has nothing to be listed as, and one
/// the site sets for itself is not the article's.
pub(super) fn links_of(body: &NodeRef, page: &str) -> Vec<Link> {
    let base = base_of(page);
    let mut seen = HashSet::new();
    body.descendants_it()
        .filter(|node| node.is_match(&LINKS))
        .filter_map(|node| {
            let url = elsewhere(&node, base.as_ref())?.to_string();
            let text = Some(collapsed(&node.text()))
                .filter(|text| !text.is_empty())
                .or_else(|| pictured(&node))
                .filter(|text| !is_site_link(text))?;
            seen.insert(url.clone()).then_some(Link { text, url })
        })
        .collect()
}

/// The article's own address, which its links are read against.
pub(super) fn base_of(page: &str) -> Option<Url> {
    Url::parse(page).ok().map(unfragmented)
}

/// The page the link `anchor` goes to, read against `base`, if it is one
/// the reader can open and not the article itself.
pub(super) fn elsewhere(anchor: &NodeRef, base: Option<&Url>) -> Option<Url> {
    let href = anchor.attr("href")?;
    let url = Url::options().base_url(base).parse(href.trim()).ok()?;
    let url = unfragmented(url);
    (is_url(url.as_str()) && Some(&url) != base).then_some(url)
}

fn unfragmented(mut url: Url) -> Url {
    url.set_fragment(None);
    url
}

/// What the picture a link is made of says it shows.
fn pictured(anchor: &NodeRef) -> Option<String> {
    let alt = anchor
        .descendants_it()
        .find(|node| node.is_match(&PICTURES))?
        .attr("alt")?;
    Some(collapsed(&alt)).filter(|alt| !alt.is_empty())
}

#[cfg(test)]
mod tests;
