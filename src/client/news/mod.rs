//! Followed news sources: which feeds, what they list, and what a reader
//! has opened from them.
//!
//! Reading a feed is apart from fetching it, as a page's article is, so
//! what a feed lists is decided over bytes and tested without a network.

use std::cmp::Reverse;
use std::io::Cursor;

use dom_query::Document;
use feed_rs::model::{Entry, Text};
use jiff::{SignedDuration, Timestamp};
use rust_i18n::t;

use crate::client::article::collapsed;
use crate::client::article::open_sites::{Post, posts_in};

mod defaults;
mod fetch;
mod kept;
mod later;

pub use defaults::default_feeds;
pub use fetch::discover;
pub use kept::{Bodies, Seen};
pub use later::{Later, Saved};

/// One feed followed: what it is called, and where it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    /// What the reader calls it.
    pub name: String,
    /// Where it is fetched from.
    pub url: String,
}

/// How far back an item is still listed.
const LISTED_FOR: SignedDuration = SignedDuration::from_hours(7 * 24);

/// The most items one source is listed with, so a busy feed cannot bury the
/// others.
const LISTED_PER_SOURCE: usize = 50;

/// One item a feed lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What the feed calls it, else its link, on one line: what opening it
    /// is remembered by.
    pub id: String,
    /// Its headline.
    pub title: String,
    /// The page it is read at.
    pub link: String,
    /// When it was published, where the feed says.
    pub published: Option<Timestamp>,
    /// Its text as the feed carries it, where it carries any: what is read
    /// when the page cannot be.
    pub text: Option<String>,
}

/// What one feed says: its own title, and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The feed's title, which a feed added by address is named by.
    pub title: Option<String>,
    /// Every item that has a headline and a page.
    pub items: Vec<Item>,
}

/// What the feed in `bytes` lists, or the posts `WordPress` lists in one's
/// place.
///
/// # Errors
///
/// The bytes are neither those nor a feed of any kind `feed-rs` reads.
pub fn parse(bytes: &[u8]) -> Result<Listing, String> {
    if let Some(posts) = posts_in(bytes) {
        return Ok(Listing {
            title: None,
            items: posts.into_iter().map(posted).collect(),
        });
    }
    let feed = feed_rs::parser::parse(Cursor::new(bytes))
        .map_err(|error| t!("news.not-a-feed", error = error).into_owned())?;
    Ok(Listing {
        title: feed
            .title
            .map(|title| plain(&title))
            .filter(|title| !title.is_empty()),
        items: feed.entries.into_iter().filter_map(item_of).collect(),
    })
}

/// The post as an item.
fn posted(post: Post) -> Item {
    Item {
        id: one_line(&post.link),
        title: collapsed(&Document::from(post.title.as_str()).root().text()),
        published: post.published.parse().ok(),
        text: Some(flattened(&post.content)).filter(|text| !text.is_empty()),
        link: post.link,
    }
}

/// The entry as an item, if it has a headline and a page to read.
fn item_of(entry: Entry) -> Option<Item> {
    let title = entry
        .title
        .as_ref()
        .map(plain)
        .filter(|title| !title.is_empty())?;
    let link = entry
        .links
        .iter()
        .find(|link| link.rel.as_deref().is_none_or(|rel| rel == "alternate"))?
        .href
        .clone();
    let text = entry
        .content
        .and_then(|content| content.body)
        .or_else(|| entry.summary.map(|summary| summary.content))
        .map(|html| flattened(&html))
        .filter(|text| !text.is_empty());
    let id = match entry.id.trim() {
        "" => one_line(&link),
        id => one_line(id),
    };
    Some(Item {
        id,
        title,
        link,
        published: entry.published.or(entry.updated).map(|at| at.timestamp()),
        text,
    })
}

/// A feed's text as it reads, whether it was written as text or as HTML.
fn plain(text: &Text) -> String {
    collapsed(&Document::from(text.content.as_str()).root().text())
}

/// HTML as the paragraphs it holds, one to a line, or as one run of text
/// where it holds none.
fn flattened(html: &str) -> String {
    let document = Document::from(html);
    let paragraphs: Vec<String> = document
        .select("p")
        .iter()
        .map(|paragraph| collapsed(&paragraph.text()))
        .filter(|paragraph| !paragraph.is_empty())
        .collect();
    if paragraphs.is_empty() {
        collapsed(&document.root().text())
    } else {
        paragraphs.join("\n")
    }
}

/// What is listed of each source's `items` at `now`, as each item's
/// source and place among its items: from each source its newest fifty
/// published within the week, then all of them newest first, an item no
/// feed dated after every dated one. An item `is_hidden` names is passed
/// over, and leaves its place to the source's next.
#[must_use]
pub fn listed<'a>(
    sources: impl IntoIterator<Item = (usize, &'a [Item])>,
    now: Timestamp,
    is_hidden: impl Fn(&Item) -> bool,
) -> Vec<(usize, usize)> {
    let since = now - LISTED_FOR;
    let mut listed = Vec::new();
    for (source, items) in sources {
        let mut recent: Vec<(Option<Timestamp>, usize)> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.published.is_none_or(|at| at >= since))
            .filter(|(_, item)| !is_hidden(item))
            .map(|(at, item)| (item.published, at))
            .collect();
        recent.sort_by_key(|(published, _)| Reverse(*published));
        recent.truncate(LISTED_PER_SOURCE);
        listed.extend(
            recent
                .into_iter()
                .map(|(published, at)| (published, source, at)),
        );
    }
    listed.sort_by_key(|(published, _, _)| Reverse(*published));
    listed
        .into_iter()
        .map(|(_, source, at)| (source, at))
        .collect()
}

/// `id` as one line's worth, a tab or a line break in it read as a space,
/// which is how the opened items are kept.
pub(crate) fn one_line(id: &str) -> String {
    id.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests;
