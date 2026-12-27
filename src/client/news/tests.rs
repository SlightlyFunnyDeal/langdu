use jiff::{SignedDuration, Timestamp};

use super::fetch::feed_link_in;
use super::{Bodies, Item, Seen, discover, listed, parse};
use crate::client::article::Web;
use crate::client::background::wait;
use crate::client::fixtures::temp_dir;

/// An RSS 2.0 feed: a CDATA headline, a description written as HTML, and an
/// item with no link, which there is no page to read at.
const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>範例新聞</title><link>https://news.example/</link>
<item><title><![CDATA[颱風今晚登陸]]></title><link>https://news.example/a/1</link>
<guid>news-1</guid><pubDate>Tue, 01 Dec 2026 08:00:00 GMT</pubDate>
<description><![CDATA[<p>颱風預計今晚登陸。</p><p>民眾應注意 安全。</p>]]></description></item>
<item><title>燈會開幕</title><link>https://news.example/a/2</link>
<pubDate>Mon, 30 Nov 2026 08:00:00 GMT</pubDate></item>
<item><title>沒有連結</title><guid>news-3</guid></item>
</channel></rss>"#;

/// An RSS 1.0 (RDF) feed.
const RDF: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/"
 xmlns:dc="http://purl.org/dc/elements/1.1/">
<channel rdf:about="https://rdf.example/"><title>RDF 新聞</title><link>https://rdf.example/</link></channel>
<item rdf:about="https://rdf.example/a/9"><title>市場開盤</title><link>https://rdf.example/a/9</link>
<dc:date>2026-12-01T06:00:00Z</dc:date></item>
</rdf:RDF>"#;

/// An Atom feed, whose entry carries its whole text as HTML.
const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>原子日報</title><id>urn:atom</id>
<updated>2026-12-01T09:00:00Z</updated>
<entry><title>科技新知</title><id>urn:atom:7</id>
<link rel="alternate" href="https://atom.example/7"/><updated>2026-12-01T09:00:00Z</updated>
<content type="html">&lt;p&gt;新的晶片今天發表。&lt;/p&gt;</content></entry>
</feed>"#;

/// A JSON Feed.
const JSON: &str = r#"{"version":"https://jsonfeed.org/version/1.1","title":"JSON 週報",
"items":[{"id":"j-1","url":"https://json.example/1","title":"週末天氣","content_text":"週末天氣晴朗。",
"date_published":"2026-11-29T00:00:00Z"}]}"#;

fn at(text: &str) -> Timestamp {
    text.parse().expect("a timestamp")
}

#[test]
fn an_rss_feed_lists_each_item_with_a_page() {
    let listing = parse(RSS.as_bytes()).expect("a feed");

    assert_eq!(listing.title.as_deref(), Some("範例新聞"));
    let titles: Vec<&str> = listing
        .items
        .iter()
        .map(|item| item.title.as_str())
        .collect();
    assert_eq!(titles, ["颱風今晚登陸", "燈會開幕"]);
    let first = &listing.items[0];
    assert_eq!(first.id, "news-1");
    assert_eq!(first.link, "https://news.example/a/1");
    assert_eq!(first.published, Some(at("2026-12-01T08:00:00Z")));
    assert_eq!(
        first.text.as_deref(),
        Some("颱風預計今晚登陸。\n民眾應注意安全。")
    );
}

/// An item with no id of its own is remembered by its page.
#[test]
fn an_item_without_an_id_is_known_by_its_link() {
    let listing = parse(RSS.as_bytes()).expect("a feed");

    assert_ne!(listing.items[1].id, "");
    assert!(listing.items[1].text.is_none());
}

#[test]
fn rdf_atom_and_json_feeds_read_alike() {
    for (feed, title, link) in [
        (RDF, "市場開盤", "https://rdf.example/a/9"),
        (ATOM, "科技新知", "https://atom.example/7"),
        (JSON, "週末天氣", "https://json.example/1"),
    ] {
        let listing = parse(feed.as_bytes()).unwrap_or_else(|why| panic!("{title}: {why}"));
        assert_eq!(listing.items.len(), 1, "{title}");
        assert_eq!(listing.items[0].title, title);
        assert_eq!(listing.items[0].link, link);
        assert!(listing.items[0].published.is_some(), "{title} is undated");
    }
    let atom = parse(ATOM.as_bytes()).expect("a feed");
    assert_eq!(atom.items[0].text.as_deref(), Some("新的晶片今天發表。"));
}

#[test]
fn a_page_is_not_a_feed() {
    assert!(
        parse(b"<!doctype html><html><body><p>\xe4\xbd\xa0\xe5\xa5\xbd</p></body></html>").is_err()
    );
}

fn item(title: &str, published: Option<Timestamp>) -> Item {
    Item {
        id: title.to_owned(),
        title: title.to_owned(),
        link: format!("https://example.test/{title}"),
        published,
        text: None,
    }
}

/// What `listed` names, as the headlines it names.
fn titles<'a>(sources: &'a [Vec<Item>], shown: &[(usize, usize)]) -> Vec<&'a str> {
    shown
        .iter()
        .map(|(source, at)| sources[*source][*at].title.as_str())
        .collect()
}

fn of(sources: &[Vec<Item>]) -> impl Iterator<Item = (usize, &[Item])> {
    sources.iter().map(Vec::as_slice).enumerate()
}

/// Newest first across the sources; an item older than a week gone, and
/// one no feed dated after every dated one.
#[test]
fn the_list_is_newest_first_and_a_week_deep() {
    let now = at("2026-12-01T12:00:00Z");
    let hours = |count: i64| Some(now - SignedDuration::from_hours(count));
    let sources = [
        vec![item("昨天", hours(24)), item("無日期", None)],
        vec![
            item("剛才", hours(1)),
            item("上個月", hours(24 * 30)),
            item("前天", hours(48)),
        ],
    ];

    let shown = listed(of(&sources), now, |_| false);

    assert_eq!(titles(&sources, &shown), ["剛才", "昨天", "前天", "無日期"]);
    assert_eq!(shown[0], (1, 0));
}

/// A busy source is cut to its newest fifty, leaving the rest standing.
#[test]
fn a_busy_source_is_cut_to_its_newest_fifty() {
    let now = at("2026-12-01T12:00:00Z");
    let busy: Vec<Item> = (0..60)
        .map(|minutes| {
            item(
                &format!("忙{minutes}"),
                Some(now - SignedDuration::from_mins(minutes)),
            )
        })
        .collect();
    let sources = [
        busy,
        vec![item("安靜", Some(now - SignedDuration::from_hours(100)))],
    ];

    let shown = listed(of(&sources), now, |_| false);
    let named = titles(&sources, &shown);

    assert_eq!(shown.iter().filter(|(source, _)| *source == 0).count(), 50);
    assert_eq!(named.last(), Some(&"安靜"));
    assert!(named.contains(&"忙49"));
    assert!(!named.contains(&"忙50"));
}

/// A hidden item is not listed, and takes no place among the newest fifty.
#[test]
fn a_hidden_item_leaves_its_place_to_the_next() {
    let now = at("2026-12-01T12:00:00Z");
    let busy = (0..51)
        .map(|minutes| {
            let published = now - SignedDuration::from_mins(minutes);
            item(&format!("忙{minutes}"), Some(published))
        })
        .collect();
    let sources = [busy];

    let shown = listed(of(&sources), now, |item| item.title == "忙0");
    let named = titles(&sources, &shown);

    assert_eq!(named.len(), 50);
    assert_eq!(named.first(), Some(&"忙1"));
    assert_eq!(named.last(), Some(&"忙50"));
}

#[test]
fn a_pages_alternate_feed_is_found_and_resolved() {
    let base = "https://site.example/news/today";
    for (head, found) in [
        (
            r#"<link rel="alternate" type="application/rss+xml" href="/rss.xml">"#,
            "https://site.example/rss.xml",
        ),
        (
            r#"<link rel="stylesheet" href="/s.css"><link rel="alternate" type="application/atom+xml" href="feed.atom">"#,
            "https://site.example/news/feed.atom",
        ),
        (
            r#"<link rel="alternate" type="application/feed+json" href="https://cdn.example/f.json">"#,
            "https://cdn.example/f.json",
        ),
    ] {
        let html = format!("<html><head>{head}</head><body></body></html>");
        assert_eq!(feed_link_in(&html, base).as_deref(), Some(found), "{head}");
    }
    let none = r#"<html><head><link rel="alternate" hreflang="en" href="/en"></head></html>"#;
    assert_eq!(feed_link_in(none, base), None);
}

/// A site named by its page is followed by the feed the page offers,
/// called by the feed's own title; a feed's own address needs no page.
#[test]
fn a_feed_is_found_from_its_sites_page() {
    let page = r#"<html><head><link rel="alternate" type="application/rss+xml" href="/rss"></head></html>"#;
    let web = Web::canned(&[
        ("https://site.example/", page),
        ("https://site.example/rss", RSS),
    ]);

    let found = |url| wait(discover(&web, url)).expect("it waits");
    let (feed, listing) = found("https://site.example/").expect("found");
    assert_eq!(feed.url, "https://site.example/rss");
    assert_eq!(feed.name, "範例新聞");
    assert_eq!(listing.items.len(), 2);

    let (direct, _) = found("https://site.example/rss").expect("a feed");
    assert_eq!(direct.url, "https://site.example/rss");
    assert!(found("https://nowhere.example/").is_err());
}

#[test]
fn a_kept_body_reads_back_by_its_address() {
    let bodies = Bodies::at(temp_dir("news-bodies"));
    assert_eq!(bodies.read("https://a.example/rss"), None);
    assert_eq!(bodies.kept_at("https://a.example/rss"), None);

    assert!(bodies.keep("https://a.example/rss", b"one"));
    assert!(bodies.keep("https://b.example/rss", b"two"));
    assert!(bodies.keep("https://a.example/rss", b"three"));

    assert_eq!(
        bodies.read("https://a.example/rss").as_deref(),
        Some(&b"three"[..])
    );
    assert_eq!(
        bodies.read("https://b.example/rss").as_deref(),
        Some(&b"two"[..])
    );
}

/// Forgetting what is old puts a whole file in the list's place rather than
/// writing into it, so one cut short cannot lose the rest: the old file is
/// still whole under a second name.
#[test]
fn the_list_of_what_was_opened_is_replaced_when_it_is_shortened() {
    let dir = temp_dir("news-seen-replaced");
    let path = dir.join("seen");
    let now = at("2026-12-01T12:00:00Z");
    let long_ago = now - SignedDuration::from_hours(24 * 40);
    let mut seen = Seen::read(&path, long_ago);
    seen.mark("old", long_ago).expect("written");
    seen.mark("new", now).expect("written");
    let before = std::fs::read_to_string(&path).expect("the file");
    let twin = dir.join("twin");
    std::fs::hard_link(&path, &twin).expect("a second name");

    let _ = Seen::read(&path, now);

    let after = std::fs::read_to_string(&path).expect("the file");
    assert_eq!(after.lines().count(), 1, "{after}");
    assert_eq!(std::fs::read_to_string(&twin).expect("the twin"), before);
}

/// What was opened is remembered across a reading of the file, and what
/// was opened more than thirty days ago is forgotten, out of the file too.
#[test]
fn an_opened_item_is_remembered_for_thirty_days() {
    let dir = temp_dir("news-seen");
    let path = dir.join("seen");
    let now = at("2026-12-01T12:00:00Z");
    let mut seen = Seen::read(&path, now - SignedDuration::from_hours(24 * 40));
    seen.mark("old", now - SignedDuration::from_hours(24 * 40))
        .expect("written");
    seen.mark("new\tline", now - SignedDuration::from_hours(24))
        .expect("written");

    let again = Seen::read(&path, now);

    assert!(again.is_seen("new line"));
    assert!(!again.is_seen("old"));
    let kept = std::fs::read_to_string(&path).expect("the file");
    assert_eq!(kept.lines().count(), 1, "{kept}");
}
