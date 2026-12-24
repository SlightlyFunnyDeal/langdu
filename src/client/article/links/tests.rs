use crate::common::naming::book_name;
use crate::reader::{Book, Link};

use crate::client::article::{article, read_kept};

const PAGE: &str = "https://news.example/a/typhoon";

/// A copy as an article is kept, its body `body`.
fn copy(body: &str) -> String {
    format!(
        r#"<!doctype html><html lang="zh-TW"><head><meta charset="utf-8"><title>颱風</title><link rel="canonical" href="{PAGE}"></head><body>{body}</body></html>"#
    )
}

fn links(body: &str) -> Vec<Link> {
    read_kept(&copy(body)).expect("a book").links
}

fn urls(body: &str) -> Vec<String> {
    links(body).into_iter().map(|link| link.url).collect()
}

#[test]
fn links_are_read_in_the_order_the_article_names_them() {
    let read = links(
        r#"<p>據<a href="https://cwa.example/b">氣象署</a>與<a href="https://moi.example/c">內政部</a>表示。</p>"#,
    );

    assert_eq!(
        read,
        vec![
            Link {
                text: "氣象署".to_owned(),
                url: "https://cwa.example/b".to_owned(),
            },
            Link {
                text: "內政部".to_owned(),
                url: "https://moi.example/c".to_owned(),
            },
        ]
    );
}

#[test]
fn a_relative_link_is_read_against_the_page() {
    assert_eq!(
        urls(r#"<p><a href="../b/next">下一篇</a>新聞。</p>"#),
        vec!["https://news.example/b/next".to_owned()]
    );
}

/// What goes nowhere the reader can open, or back to the article itself,
/// is no link to list.
#[test]
fn only_links_to_another_page_are_kept() {
    let read = urls(
        r##"<p><a href="#note">註</a><a href="https://news.example/a/typhoon#top">頂端</a><a href="mailto:a@news.example">信</a><a href="javascript:void(0)">分享</a><a href="https://news.example/c#part">別篇</a>文字。</p>"##,
    );

    assert_eq!(read, vec!["https://news.example/c".to_owned()]);
}

#[test]
fn a_page_linked_twice_is_listed_once_with_its_first_text() {
    let read = links(
        r#"<p><a href="https://news.example/c">颱風動態</a>見前文。</p><p><a href="https://news.example/c">更多</a>見此。</p>"#,
    );

    assert_eq!(read.len(), 1);
    assert_eq!(read[0].text, "颱風動態");
}

/// A picture linked rather than words is listed as what it says it shows;
/// one that says nothing - a banner, a button - has nothing to be listed as.
#[test]
fn a_picture_linked_is_listed_as_what_it_shows_or_not_at_all() {
    let read = links(
        r#"<p><a href="https://news.example/map"><img src="a.svg" alt="颱風路徑圖"></a><a href="https://news.example/donate"><img src="b.svg" alt=""></a><a href="https://news.example/ad"><img src="c.jpg"></a>圖。</p>"#,
    );

    assert_eq!(
        read,
        vec![Link {
            text: "颱風路徑圖".to_owned(),
            url: "https://news.example/map".to_owned(),
        }]
    );
}

/// The links a site sets for itself, in words or as a picture, are not the
/// article's: 中央社's and 科技新報's, 2026-12-22. A story about one is.
#[test]
fn the_sites_own_links_are_not_listed() {
    let read = urls(
        r#"<p>據<a href="https://cwa.example/b">氣象署</a>表示，<a href="/b/app">App下載量創新高</a>。</p><div><a href="/donate/"><img src="a.svg" alt="小額贊助"></a><a href="https://apps.example/id4"><img src="b.svg" alt="iOS App下載"></a><a href="/aboutus/">《關於請喝咖啡的 Q &amp; A》</a></div>"#,
    );

    assert_eq!(
        read,
        vec!["https://cwa.example/b", "https://news.example/b/app"]
    );
}

/// A link's words stay in the sentence they are part of, so reading the
/// links out changes no copy's text, and so no book's name or place.
#[test]
fn reading_the_links_leaves_the_text_and_the_name_as_they_were() {
    let book = read_kept(&copy(
        r#"<p>據<a href="https://cwa.example/b">氣象署</a>表示，颱風將登陸。</p>"#,
    ))
    .expect("a book");
    let bare = Book {
        links: Vec::new(),
        ..book.clone()
    };

    assert!(
        book.chapters[0]
            .text
            .ends_with("據氣象署表示，颱風將登陸。")
    );
    assert_eq!(book_name(&book), book_name(&bare));
}

/// The links the article's body names reach the copy and are read back;
/// the site's navigation around it does not.
#[test]
fn a_fetched_page_keeps_its_articles_links_and_not_its_navigation() {
    let paragraph = "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。</p>";
    let html = format!(
        r#"<html><head><title>颱風</title></head><body><nav><a href="/">首頁</a></nav><article>{}<p>詳情請見<a href="https://cwa.example/typhoon">氣象署網站</a>的最新說明與颱風路徑圖。</p></article></body></html>"#,
        paragraph.repeat(3)
    );

    let page = article(&html, PAGE).expect("an article");

    let read: Vec<_> = page
        .book
        .links
        .iter()
        .map(|link| link.url.as_str())
        .collect();
    assert_eq!(read, vec!["https://cwa.example/typhoon"]);
}
