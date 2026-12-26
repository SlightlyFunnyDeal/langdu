//! The sites that let a page of a browser read them, which few do and only
//! through an interface of their own: Wikimedia's wikis, and any site run by
//! `WordPress` that leaves its own on. Which address asks for what a reader
//! would open, and what the answer holds, as the HTML every article is read
//! from. An address is always asked for over TLS, as a page may no other way.

use dom_query::Document;
use quick_xml::escape::escape;
use serde_json::Value;
use url::{Position, Url};

use super::copy::PUBLISHED;

/// The wikis Wikimedia runs, by what their hosts end in.
const WIKIS: [&str; 8] = [
    ".wikipedia.org",
    ".wikisource.org",
    ".wiktionary.org",
    ".wikinews.org",
    ".wikiquote.org",
    ".wikibooks.org",
    ".wikivoyage.org",
    ".wikiversity.org",
];

/// The part of a wiki page's path that names no script.
const UNSCRIPTED: &str = "wiki";

/// The script a page is asked for in where its address names none, which
/// would mix the two as each writer left them.
const SCRIPT: &str = "zh-tw";

/// What is asked of a wiki: the page alone, as it would be read.
const PARSED: &str = "action=parse&format=json&formatversion=2&origin=*&redirects=1&prop=text%7Cdisplaytitle&disableeditsection=1&disabletoc=1&disablelimitreport=1";

/// Where `WordPress` lists its posts, and what is asked of each.
const POSTS: &str = "/wp-json/wp/v2/posts";
const FIELDS: &str = "_fields=link,date_gmt,title,content";

/// How many posts a site is asked for as a feed, which would list as many.
const LISTED: usize = 40;

/// A post as `WordPress` gives it, its headline and text in HTML.
pub(crate) struct Post {
    /// The page it is read at.
    pub(crate) link: String,
    /// When it was published, in UTC.
    pub(crate) published: String,
    /// Its headline.
    pub(crate) title: String,
    /// Its text, whole.
    pub(crate) content: String,
}

/// Where the page at `url` is asked for, if it is one of Wikimedia's.
pub(super) fn wiki_address(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.replace(".m.", ".");
    if !WIKIS.iter().any(|wiki| host.ends_with(wiki)) {
        return None;
    }
    let (script, title) = named_in(&url)?;
    let script = match script {
        _ if !host.starts_with("zh.") => String::new(),
        UNSCRIPTED => format!("&variant={SCRIPT}"),
        script => format!("&variant={script}"),
    };
    let title = as_value(title);
    Some(format!(
        "https://{host}/w/api.php?{PARSED}{script}&page={title}"
    ))
}

/// The script and the title a wiki page's address names, `/zh-tw/老子`.
fn named_in(url: &Url) -> Option<(&str, &str)> {
    let (script, title) = url.path().strip_prefix('/')?.split_once('/')?;
    let is_page = script == UNSCRIPTED || script.starts_with("zh");
    (is_page && !title.is_empty()).then_some((script, title))
}

/// A path's own text as a query's value, where two more characters would
/// mean something else.
fn as_value(path: &str) -> String {
    path.replace('&', "%26").replace('+', "%2B")
}

/// The page `answer` holds, which was asked for by [`wiki_address`]: its
/// links to other pages of the wiki in the script `url` names.
///
/// # Errors
///
/// The wiki has no such page, or answered with something else.
pub(super) fn wiki_page(answer: &[u8], url: &str) -> Result<String, String> {
    let answer: Value = serde_json::from_slice(answer).map_err(|error| error.to_string())?;
    let parsed = &answer["parse"];
    let Some(text) = parsed["text"].as_str() else {
        let said = answer["error"]["info"].as_str().unwrap_or_default();
        return Err(said.to_owned());
    };
    let address = Url::parse(url).ok();
    let script = address
        .as_ref()
        .and_then(named_in)
        .map(|(script, _)| script);
    let text = match script {
        Some(script) if script != UNSCRIPTED => {
            text.replace(r#"href="/wiki/"#, &format!(r#"href="/{script}/"#))
        }
        _ => text.to_owned(),
    };
    let title = parsed["displaytitle"].as_str().unwrap_or_default();
    let lang = script.filter(|script| *script != UNSCRIPTED);
    Ok(written(lang.unwrap_or(SCRIPT), title, None, &text))
}

/// Where the page at `url` is asked for as a post, should `WordPress` run
/// its site: by its number or its name, whichever its address ends in.
pub(super) fn post_address(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let last = (url.path_segments()?).rfind(|part| !part.is_empty())?;
    let which = if last.bytes().all(|byte| byte.is_ascii_digit()) {
        format!("/{last}?")
    } else {
        format!("?slug={}&", as_value(last))
    };
    Some(format!("https://{}{POSTS}{which}{FIELDS}", site_of(&url)))
}

/// The page `answer` holds, if the post published at `url` is in it: a
/// number is not always a post's, nor a name its alone.
pub(super) fn post_page(answer: &[u8], url: &str) -> Option<String> {
    let path = |url: &str| {
        let url = Url::parse(url).ok()?;
        Some(url.path().trim_end_matches('/').to_ascii_lowercase())
    };
    let post = (posts_in(answer)?.into_iter()).find(|post| path(&post.link) == path(url))?;
    let published = Some(post.published.as_str());
    Some(written("", &post.title, published, &post.content))
}

/// Where the newest posts of the site `url` is at are asked for, should
/// `WordPress` run it.
pub(super) fn posts_address(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let site = site_of(&url);
    Some(format!("https://{site}{POSTS}?per_page={LISTED}&{FIELDS}"))
}

fn site_of(url: &Url) -> &str {
    &url[Position::BeforeHost..Position::AfterPort]
}

/// The posts in `answer`, a list of them or one alone, if that is what it
/// holds and it holds any.
pub(crate) fn posts_in(answer: &[u8]) -> Option<Vec<Post>> {
    let posts = match serde_json::from_slice(answer).ok()? {
        Value::Array(posts) => posts,
        post => vec![post],
    };
    let posts: Vec<Post> = posts.iter().map(post_of).collect::<Option<_>>()?;
    (!posts.is_empty()).then_some(posts)
}

fn post_of(post: &Value) -> Option<Post> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    Some(Post {
        link: text(&post["link"])?,
        published: format!("{}Z", post["date_gmt"].as_str()?),
        title: text(&post["title"]["rendered"])?,
        content: text(&post["content"]["rendered"])?,
    })
}

/// An article as a page, its `title` and `body` in HTML.
fn written(lang: &str, title: &str, published: Option<&str>, body: &str) -> String {
    let title = Document::from(title).root().text().to_string();
    let published = published.map_or_else(String::new, |published| {
        let published = escape(published);
        format!(r#"<meta property="{PUBLISHED}" content="{published}">"#)
    });
    format!(
        r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><title>{}</title>{published}</head><body><article>{body}</article></body></html>"#,
        escape(lang),
        escape(&title),
    )
}

#[cfg(test)]
mod tests;
