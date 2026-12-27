//! What a page of a browser asks of the sites that let it, and what it makes
//! of answers cut from theirs.

use crate::client::article::{Page, Web};
use crate::client::background::wait;
use crate::client::news::{discover, parse};
use crate::reader::{BlockKind, Link};

use super::{post_address, posts_address, wiki_address};

const PARAGRAPHS: &str = "<p>《老子》，又稱《道德經》，是先秦時期的一部重要著作，相傳為<a href=\"/wiki/%E8%80%81%E5%AD%90\" title=\"老子\">老子</a>所撰寫，為其時諸子所共仰。</p><h2 id=\"成書\">成書</h2><p>成書的年代過去多有爭論，至今仍無法確定；根據一九九三年出土的郭店楚簡推算，成書年代至少在戰國中前期。</p><p>全書分上下兩篇，原文上篇為德經，下篇為道經，不分章，後來改為道經在前，德經在後，並分為八十一章。</p>";

fn wiki_answer() -> String {
    serde_json::json!({ "parse": {
        "title": "老子 (書)",
        "displaytitle": "<span lang=\"zh-Hant-TW\" dir=\"ltr\"><span class=\"mw-page-title-main\">老子 (書)</span></span>",
        "text": format!("<div class=\"mw-content-ltr mw-parser-output\" lang=\"zh-Hant-TW\" dir=\"ltr\">{PARAGRAPHS}</div>"),
    }})
    .to_string()
}

const POST: &str = "https://technews.tw/2026/12/27/webb-telescope/";

fn post(link: &str) -> serde_json::Value {
    serde_json::json!({
        "date_gmt": "2026-12-26T16:00:51",
        "link": link,
        "title": { "rendered": "韋伯望遠鏡捕捉&#8220;初代&#8221;恆星" },
        "content": { "rendered": PARAGRAPHS.replace("/wiki/", "https://technews.tw/tag/"), "protected": false },
    })
}

/// The article at `url` where only the addresses in `answers` answer.
fn opened(url: &str, answers: &[(&str, &str)]) -> Result<Page, String> {
    wait(Web::canned_in_a_page(answers).page(url)).expect("it waits")
}

/// A wiki is asked at its own host for the page its address names, in the
/// script it names; one that names none is asked for in one script, and a
/// wiki of another language in its own.
#[test]
fn a_wiki_page_is_asked_for_in_the_script_its_address_names() {
    let asked = |url: &str| {
        let asked = wiki_address(url)?;
        let (host, query) = asked.split_once("/w/api.php?")?;
        let (_, wanted) = query.split_once("&disablelimitreport=1")?;
        Some(format!("{host} {wanted}"))
    };
    for (url, wanted) in [
        (
            "https://zh.wikipedia.org/wiki/老子",
            "https://zh.wikipedia.org &variant=zh-tw&page=%E8%80%81%E5%AD%90",
        ),
        (
            "https://zh.m.wikipedia.org/zh-cn/A+B&C#part",
            "https://zh.wikipedia.org &variant=zh-cn&page=A%2BB%26C",
        ),
        (
            "http://zh.wikisource.org/zh-hant/a/b?x=1",
            "https://zh.wikisource.org &variant=zh-hant&page=a/b",
        ),
        (
            "https://ja.wikipedia.org/wiki/a",
            "https://ja.wikipedia.org &page=a",
        ),
    ] {
        assert_eq!(asked(url).as_deref(), Some(wanted), "{url}");
    }
    for not_a_page in [
        "https://zh.wikipedia.org/",
        "https://zh.wikipedia.org/wiki/",
        "https://zh.wikipedia.org/w/index.php?title=a",
        "https://notwikipedia.org/wiki/a",
        "https://example.org/wiki/a",
    ] {
        assert_eq!(asked(not_a_page), None, "{not_a_page}");
    }
}

/// A wiki's page reads as any other article: its title, headings and text,
/// and its links, which go on in the script it was opened in.
#[test]
fn a_wiki_page_reads_as_an_article() {
    for (path, linked) in [("wiki", "wiki"), ("zh-cn", "zh-cn")] {
        let url = format!("https://zh.wikipedia.org/{path}/道德經");
        let asked = wiki_address(&url).expect("a wiki's");
        let page = opened(&url, &[(&asked, &wiki_answer())]).expect("an article");
        let book = page.book;

        assert_eq!(book.title, "老子(書)");
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks[2].kind, BlockKind::Heading(2), "{blocks:?}");
        assert_eq!(blocks.len(), 5);
        let url = format!("https://zh.wikipedia.org/{linked}/%E8%80%81%E5%AD%90");
        let text = "老子".to_owned();
        assert_eq!(book.links, [Link { text, url }]);
    }
}

/// What a wiki says of a page it does not have is why it did not open.
#[test]
fn a_page_a_wiki_lacks_says_so() {
    let url = "https://zh.wikipedia.org/wiki/a";
    let asked = wiki_address(url).expect("a wiki's");
    let answer = r#"{"error":{"code":"missingtitle","info":"The page does not exist."}}"#;

    let why = opened(url, &[(&asked, answer)]).expect_err("no page");

    assert!(why.contains("The page does not exist."), "{why}");
}

/// A post is asked for by its number or by its name, whichever its address
/// ends in, at the root of its site.
#[test]
fn a_post_is_asked_for_by_what_its_address_ends_in() {
    for (url, wanted) in [
        (
            "https://www.newsmarket.com.tw/blog/245885/",
            "https://www.newsmarket.com.tw/wp-json/wp/v2/posts/245885?",
        ),
        (
            "http://site.example:8080/2026/12/27/a+name?utm=1#part",
            "https://site.example:8080/wp-json/wp/v2/posts?slug=a%2Bname&",
        ),
    ] {
        let asked = post_address(url, 7).expect("a page's");
        let which = asked.strip_suffix("_fields=link,date_gmt,title,content&hour=7");
        assert_eq!(which, Some(wanted));
    }
    assert_eq!(post_address("https://site.example/", 0), None);
}

/// A cache in front of a site keeps an answer by its address, so the news is
/// asked for at another each hour, which differs in nothing else.
#[test]
fn a_site_is_asked_at_another_address_each_hour() {
    let at = |hour| posts_address(POST, hour).expect("a site's");

    assert_eq!(at(7), at(7));
    let without = at(7).replace("&hour=7", "");
    assert_eq!(at(8), format!("{without}&hour=8"));
}

/// A post reads as an article, whether it is answered alone or in a list.
#[test]
fn a_post_reads_as_an_article() {
    let asked = post_address(POST, 0).expect("a page's");
    let alone = post(POST);
    for answer in [alone.to_string(), format!("[{alone}]")] {
        let book = opened(POST, &[(&asked, &answer)]).expect("an article").book;

        assert_eq!(book.title, "韋伯望遠鏡捕捉“初代”恆星");
        assert_eq!(book.published.as_deref(), Some("2026-12-26T16:00:51Z"));
        assert_eq!(book.chapters[0].blocks.len(), 5);
        assert_eq!(book.links.len(), 1);
    }
}

/// A site with no such post is asked for the page itself, as is one whose
/// post of that number or name is another page.
#[test]
fn a_page_that_is_no_post_is_asked_for_itself() {
    let asked = post_address(POST, 0).expect("a page's");
    let itself = format!("<title>頁面本身</title><article>{PARAGRAPHS}</article>");
    let another = post("https://technews.tw/2020/01/01/webb-telescope/").to_string();
    for answer in ["[]", "<html>", r#"{"code":"rest_no_route"}"#, &another] {
        let page = opened(POST, &[(&asked, answer), (POST, &itself)]).expect("an article");
        assert_eq!(page.book.title, "頁面本身", "{answer}");
    }
    let page = opened(POST, &[(POST, &itself)]).expect("an article");
    assert_eq!(page.book.title, "頁面本身");
    assert!(opened(POST, &[]).is_err());
}

/// The installed reader asks for what it is given and nothing else.
#[test]
fn the_installed_reader_asks_for_the_page_itself() {
    let asked = post_address(POST, 0).expect("a page's");
    let list = posts_address(POST, 0).expect("a site's");
    let answer = post(POST).to_string();
    let web = Web::canned(&[(&asked, &answer), (&list, &answer)]);

    assert!(wait(web.page(POST)).expect("it waits").is_err());
    assert!(wait(web.get(POST)).expect("it waits").is_err());
}

/// A site is followed by any address of its own, called by its host, and
/// lists its posts with their text.
#[test]
fn a_site_is_followed_by_the_posts_it_lists() {
    let site = "https://technews.tw/";
    let list = posts_address(site, 0).expect("a site's");
    assert_eq!(posts_address(POST, 0).as_ref(), Some(&list));
    let answer = format!("[{},{}]", post(POST), post("https://technews.tw/b/"));
    let web = Web::canned_in_a_page(&[(&list, &answer)]);

    let (feed, listing) = wait(discover(&web, site))
        .expect("it waits")
        .expect("a feed");

    assert_eq!(
        (feed.name.as_str(), feed.url.as_str()),
        ("technews.tw", site)
    );
    let refreshed = wait(web.get(&feed.url)).expect("it waits").expect("a list");
    assert_eq!(listing, parse(&refreshed).expect("the same list"));
    assert_eq!(listing.items[1].link, "https://technews.tw/b/");
    let item = &listing.items[0];
    assert_eq!((item.id.as_str(), item.link.as_str()), (POST, POST));
    assert_eq!(item.title, "韋伯望遠鏡捕捉“初代”恆星");
    let published = item.published.expect("a time").to_string();
    assert_eq!(published, "2026-12-26T16:00:51Z");
    let text = item.text.as_deref().expect("its text");
    assert!(text.starts_with("《老子》，又稱《道德經》"), "{text}");
    assert_eq!(text.lines().count(), 3);
}

/// A feed a site lets any page read is followed as it is.
#[test]
fn a_feed_a_site_lets_a_page_read_is_read_itself() {
    let url = "https://site.example/feed";
    let feed = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>範例</title></feed>"#;
    let web = Web::canned_in_a_page(&[(url, feed)]);

    let (feed, _) = wait(discover(&web, url))
        .expect("it waits")
        .expect("a feed");

    assert_eq!(feed.name, "範例");
}
