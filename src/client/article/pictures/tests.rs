mod carried;

use dom_query::Document;

use super::{drop_captions, drop_counts};
use crate::client::article::{article, block_nodes};

const OPENING: &str =
    "颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。";
const CAPTION: &str = "基隆市警三分局長陳盈元，體恤同仁低溫執勤辛勞，特別準備熱騰騰的冬至湯圓作為夜點，讓執勤同仁倍感溫馨。（警方提供）";

/// The blocks left of an article of its opening line and `body`.
fn left(body: &str) -> Vec<String> {
    let document = Document::from(format!("<html><body><p>{OPENING}</p>{body}</body></html>"));
    drop_captions(&document.root());
    drop_counts(&document.root());
    block_nodes(&document.root())
        .map(|(_, text)| text)
        .collect()
}

/// The two ways 自由時報 was seen to set a caption on 2026-12-22, which its
/// picture says too.
#[test]
fn a_caption_its_picture_says_goes() {
    for captioned in [
        format!(r#"<div><div><img src="a.jpg" alt="{CAPTION}"></div><p>{CAPTION}</p></div>"#),
        format!(r#"<p><span><img src="a.jpg" alt="{CAPTION}"></span><span>{CAPTION}</span></p>"#),
    ] {
        assert_eq!(left(&captioned), [OPENING], "{captioned}");
    }
}

/// What a picture says is the article's own where it is a heading, or where
/// the line stands among others and not under the picture; and a line under a
/// picture is, where the picture says something else.
#[test]
fn a_line_of_the_articles_beside_a_picture_stays() {
    for (body, kept) in [
        (
            r#"<div><img src="a.jpg" alt="各地準備"><h2>各地準備</h2></div>"#.to_owned(),
            "各地準備",
        ),
        (
            format!(r#"<div><img src="a.jpg" alt="{CAPTION}"><p>{CAPTION}</p><p>其他。</p></div>"#),
            CAPTION,
        ),
        (
            format!(r#"<div><img src="a.jpg" alt="湯圓"><p>{CAPTION}</p></div>"#),
            CAPTION,
        ),
    ] {
        assert!(left(&body).iter().any(|text| text == kept), "{body}");
    }
}

/// A picture that loads late is gone once readability is done, and its
/// caption still goes; a story's card stays in the article's links.
#[test]
fn a_late_pictures_caption_goes_and_a_linked_card_stays_listed() {
    let paragraph = format!("<p>{OPENING}</p>").repeat(3);
    let html = format!(
        r#"<html><head><title>湯圓</title></head><body><article>{paragraph}<div class="photo"><div><img class="lazy" src="assets/images/default800.jpg" alt="{CAPTION}"></div><p>{CAPTION}</p></div>{paragraph}<ul><li><a href="/b/yen"><img src="b.jpg" alt="美元強勢日圓跌破160"><span>美元強勢日圓跌破160</span></a></li></ul></article></body></html>"#
    );

    let book = article(&html, "https://news.example/a/soup")
        .expect("an article")
        .book;

    assert!(!book.chapters[0].text.contains(CAPTION));
    let read: Vec<_> = book.links.iter().map(|link| link.url.as_str()).collect();
    assert_eq!(read, ["https://news.example/b/yen"]);
}

/// 報導者's gallery counts its pictures under them, 2026-12-22; a number that
/// heads a part of the article is its own.
#[test]
fn a_gallerys_count_goes_and_a_parts_number_stays() {
    assert_eq!(left("<p><span>1</span><span>3</span></p>"), [OPENING]);
    assert_eq!(left("<p>1</p>"), [OPENING, "1"]);
    assert_eq!(left("<p><b>2</b></p>"), [OPENING, "2"]);
}
