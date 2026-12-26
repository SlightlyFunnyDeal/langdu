//! Fetching a feed, and finding the feed a site offers from its page.

use dom_query::Document;
use rust_i18n::t;
use url::Url;

use super::{Feed, Listing, parse};
use crate::client::article::{Web, host_of};

/// The kinds of document a page's alternate link names a feed by.
const FEED_TYPES: [&str; 4] = [
    "application/rss+xml",
    "application/atom+xml",
    "application/feed+json",
    "application/json",
];

/// The feed `url` names - a feed's own address, or a page offering one -
/// named by its own title, and what it lists, each address fetched
/// through `web`.
///
/// # Errors
///
/// Nothing could be fetched, or neither the address nor the feed its page
/// names reads as a feed.
pub async fn discover(web: &Web, url: &str) -> Result<(Feed, Listing), String> {
    let bytes = web.get(url).await?;
    if let Ok(listing) = parse(&bytes) {
        return Ok((named(url, &listing), listing));
    }
    let html = String::from_utf8_lossy(&bytes);
    let found =
        feed_link_in(&html, url).ok_or_else(|| t!("news.no-feed", url = url).into_owned())?;
    let listing = parse(&web.get(&found).await?)?;
    Ok((named(&found, &listing), listing))
}

/// The feed at `url`, called by its own title, else by its site.
fn named(url: &str, listing: &Listing) -> Feed {
    let site = || host_of(url).unwrap_or_else(|| url.to_owned());
    Feed {
        name: listing.title.clone().unwrap_or_else(site),
        url: url.to_owned(),
    }
}

/// The first feed `html` names as its alternate, as an address resolved
/// against the page it came from at `base`.
#[must_use]
pub fn feed_link_in(html: &str, base: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    let document = Document::from(html);
    document
        .select(r#"link[rel~="alternate"][href]"#)
        .iter()
        .filter(|link| {
            link.attr("type")
                .is_some_and(|kind| FEED_TYPES.contains(&kind.trim().to_ascii_lowercase().as_str()))
        })
        .find_map(|link| base.join(link.attr("href")?.trim()).ok())
        .map(String::from)
}
