//! An article as it is kept: the tree readability extracted, in a small page
//! of its own whose head says what it is - and that page read back into the
//! book, which is how every article is read, kept or not.

use crate::reader::{BlockKind, Book};
use dom_query::Document;
use dom_smoothie::Extracted;
use jiff::civil::Date;
use quick_xml::escape::escape;
use rust_i18n::t;
use url::Url;

use super::links::links_of;
use super::{HEADLINE, blocks_of, chapter_of, collapsed, host_of, language_of};

/// The page an article is kept as: its headline, address, language and site
/// in the head, and the extracted tree as the body.
pub(super) fn written(found: &Extracted, headline: &str, url: &str) -> String {
    let metadata = &found.metadata;
    let lang = metadata.lang.as_deref().unwrap_or_default();
    let head = format!(
        r#"<link rel="canonical" href="{}">{}{}"#,
        escape(url),
        meta(SITE, metadata.site_name.as_deref()),
        meta(PUBLISHED, metadata.published_time.as_deref()),
    );
    page_of(lang, headline, &head, &found.root().html())
}

/// A page in the language `lang` titled `title`, its `head` and `body` in HTML.
pub(super) fn page_of(lang: &str, title: &str, head: &str, body: &str) -> String {
    format!(
        r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><title>{}</title>{head}</head><body>{body}</body></html>"#,
        escape(lang),
        escape(title),
    )
}

/// What a page's head says `value` with; nothing where there is none.
pub(super) fn meta(name: &str, value: Option<&str>) -> String {
    value.map_or_else(String::new, |value| {
        format!(r#"<meta name="{name}" content="{}">"#, escape(value))
    })
}

/// The `<meta>` names the site and the time of publication are kept under.
const SITE: &str = "og:site_name";
pub(super) const PUBLISHED: &str = "article:published_time";

/// The headline of a kept article and the address it was read from, without
/// reading the article.
#[must_use]
pub fn head_of(html: &str) -> (String, Option<String>) {
    // The article may carry megabytes of pictures after it.
    let head = html.split_once("</head>").map_or(html, |(head, _)| head);
    head_in(&Document::from(head))
}

fn head_in(document: &Document) -> (String, Option<String>) {
    let url = document.select(r#"link[rel="canonical"]"#).attr("href");
    (
        collapsed(&document.select("title").text()),
        url.map(|href| href.to_string()),
    )
}

/// The book a kept article reads as: its body walked for headings,
/// paragraphs, list items, quotations and the pictures it carries, with the
/// headline put back first, and for the pages it links to; its site and time of publication from its
/// head, else from its address.
///
/// # Errors
///
/// The copy holds no text to read.
pub fn read_kept(html: &str) -> Result<Book, String> {
    let document = Document::from(html);
    let (title, url) = head_in(&document);
    let url = url.unwrap_or_default();
    let lang = document
        .select("html")
        .attr("lang")
        .map(|lang| lang.to_string());
    let meta = |name: &str| {
        let content = document
            .select(&format!(r#"meta[name="{name}"]"#))
            .attr("content")?;
        let content = content.trim();
        (!content.is_empty()).then(|| content.to_owned())
    };
    let body = document.select("body");
    let body = body.nodes().first();
    let (blocks, images) = body.map(blocks_of).unwrap_or_default();
    if blocks.is_empty() {
        return Err(t!("article.not-found", url = url).into_owned());
    }
    let site = meta(SITE).or_else(|| host_of(&url));
    let published = meta(PUBLISHED).or_else(|| dated_by(&url).map(|day| day.to_string()));
    let links = body.map(|body| links_of(body, &url)).unwrap_or_default();
    // Readability takes a heading that repeats the title out of the article,
    // which would leave the headline where the voice never reads it.
    let headline = (!title.is_empty()).then(|| (BlockKind::Heading(HEADLINE), title.clone()));
    let language = lang.filter(|lang| !lang.is_empty());
    Ok(Book {
        chapters: vec![chapter_of(headline.into_iter().chain(blocks), &title)],
        language: Some(language_of(language.as_deref())),
        title,
        site,
        published,
        links,
        images,
        ..Book::default()
    })
}

/// The day an address files its page under, `/2026/12/20/`, as `WordPress`
/// does.
fn dated_by(url: &str) -> Option<Date> {
    let url = Url::parse(url).ok()?;
    let parts: Vec<_> = url.path_segments()?.collect();
    (parts.windows(3)).find_map(|day| day.join("-").parse().ok())
}
