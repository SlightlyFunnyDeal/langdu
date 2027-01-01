//! The pictures a kept article carries, read back out of its copy.

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::client::article::read_kept;
use crate::client::fixtures::png;
use crate::common::naming::book_name;
use crate::epub::{Credits, Narration, Narrator, read_book, write_book};
use crate::reader::{BlockKind, Book};

/// The copy of an article of four paragraphs, with `between` after the
/// second and `after` at its end.
fn copy(between: &str, after: &str) -> String {
    let paragraph = |nth: &str| {
        format!("<p>{nth}、颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p>")
    };
    format!(
        r#"<!doctype html><html lang="zh-TW"><head><title>颱風來襲</title></head><body><div>{}{}{between}{}{}</div>{after}</body></html>"#,
        paragraph("一"),
        paragraph("二"),
        paragraph("三"),
        paragraph("四"),
    )
}

fn img(media_type: &str, bytes: &[u8]) -> String {
    let bytes = STANDARD.encode(bytes);
    format!(r#"<figure><img src="data:{media_type};base64,{bytes}" alt="海邊 的浪"></figure>"#)
}

fn read(html: &str) -> Book {
    read_kept(html).expect("an article")
}

/// A picture is a block between the paragraphs it stands between, and the
/// article reads, and is named, as it does without it.
#[test]
fn a_carried_picture_is_a_block_where_it_stands() {
    let bytes = png(300, 200);
    let plain = read(&copy("", ""));

    let book = read(&copy(&img("image/png", &bytes), ""));

    let chapter = &book.chapters[0];
    let BlockKind::Image { href, alt } = &chapter.blocks[3].kind else {
        panic!("{:?} is no picture", chapter.blocks[3]);
    };
    assert_eq!(alt, "海邊的浪");
    assert!(chapter.blocks[3].span.is_empty());
    assert_eq!(book.images.len(), 1);
    assert_eq!(book.images[0].href, *href);
    assert_eq!(book.images[0].media_type, "image/png");
    assert_eq!(book.images[0].bytes, bytes);
    assert_eq!(chapter.text, plain.chapters[0].text);
    assert_eq!(book_name(&book), book_name(&plain));
    let spans = |book: &Book| {
        let blocks = book.chapters[0].blocks.iter();
        let read = blocks.filter(|block| !block.span.is_empty());
        read.map(|block| block.span.clone()).collect::<Vec<_>>()
    };
    assert_eq!(spans(&book), spans(&plain));
}

/// A copy kept before pictures were names them by address; a page sets marks
/// of its own in the same way as a picture is carried, and may say anything.
#[test]
fn only_a_picture_of_the_articles_own_is_read() {
    for other in [
        r#"<img src="https://news.example/a.jpg">"#.to_owned(),
        img("image/png", &png(300, 40)),
        img("image/png", &png(120, 120)),
        img(
            "image/svg+xml",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
        ),
        img("image/png", b"no picture"),
        r#"<img src="data:image/png;base64,***">"#.to_owned(),
    ] {
        let book = read(&copy(&other, ""));

        assert_eq!(book.images.len(), 0, "{other}");
        assert_eq!(book.chapters[0].blocks.len(), 5, "{other}");
    }
}

/// What stands under a heading with no text after it is the site's list of
/// other stories, pictures and all; a picture that ends the article is its own.
#[test]
fn a_picture_under_the_sites_last_heading_goes_with_it() {
    let picture = img("image/png", &png(300, 200));
    let plain = read(&copy("", "<h2>延伸閱讀</h2>"));

    let listed = read(&copy(&picture, &format!("<h2>延伸閱讀</h2>{picture}")));
    let ending = read(&copy("", &picture));

    assert_eq!(listed.images.len(), 1);
    assert_eq!(listed.chapters[0].text, plain.chapters[0].text);
    assert_eq!(ending.images.len(), 1);
    assert!(matches!(
        ending.chapters[0].blocks.last().map(|block| &block.kind),
        Some(BlockKind::Image { .. })
    ));
}

/// A copy of pictures alone is no article.
#[test]
fn pictures_with_no_text_are_no_article() {
    let picture = img("image/png", &png(300, 200));

    assert!(read_kept(&format!("<html><body>{picture}</body></html>")).is_err());
}

/// An article written out as an EPUB has its pictures in it.
#[test]
fn an_exported_article_carries_its_pictures() {
    let bytes = png(300, 200);
    let book = read(&copy(&img("image/png", &bytes), ""));
    let credits = Credits {
        narrator: Narrator {
            speaker: "speaker".to_owned(),
            checkpoint: "checkpoint".to_owned(),
        },
        translator: None,
    };

    let mut epub = Vec::new();
    let unread = |_: &str| None::<Narration>;
    write_book(book, &credits, unread, &mut epub).expect("the book is written");
    let again = read_book(Cursor::new(epub)).expect("the book reads back");

    assert_eq!(again.images.len(), 1);
    assert_eq!(again.images[0].bytes, bytes);
    let BlockKind::Image { href, .. } = &again.chapters[0].blocks[3].kind else {
        panic!("{:?} is no picture", again.chapters[0].blocks[3]);
    };
    assert_eq!(again.images[0].href, *href);
}
