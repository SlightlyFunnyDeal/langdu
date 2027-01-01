use std::io::Cursor;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use super::{HEAVY, LONGEST_KEPT, MOST};
use crate::client::article::{Page, Web, article};
use crate::client::background::wait;
use crate::client::fixtures::png;
use crate::reader::{BlockKind, Book};

const URL: &str = "https://news.example/a/typhoon";
const PICTURE: &str = "https://news.example/a/wave.jpg";

/// A page whose article has `pictures` between its paragraphs.
fn page(pictures: &str) -> String {
    let paragraph =
        "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨。</p>";
    let paragraphs = paragraph.repeat(3);
    format!(
        "<html lang=\"zh-TW\"><head><title>颱風來襲</title></head><body><article>{paragraphs}{pictures}{paragraphs}</article></body></html>"
    )
}

/// The article of a page with `pictures`, and those of them `answers` has.
fn pictured(pictures: &str, answers: &[(&str, &[u8])]) -> Page {
    let found = article(&page(pictures), URL).expect("an article");
    wait(Web::canned(answers).pictured(found, URL)).expect("it waits")
}

/// What `book` shows, by what each picture is said to show.
fn shown(book: &Book) -> Vec<&str> {
    let blocks = book.chapters[0].blocks.iter();
    blocks
        .filter_map(|block| match &block.kind {
            BlockKind::Image { alt, .. } => Some(alt.as_str()),
            _ => None,
        })
        .collect()
}

fn written(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).expect("a picture");
    bytes.into_inner()
}

/// Every dot of it another colour, which no format makes small.
fn noise(width: u32, height: u32) -> RgbImage {
    let mut last = 1_u32;
    RgbImage::from_fn(width, height, |_, _| {
        last = last.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, _] = last.to_be_bytes();
        Rgb([red, green, blue])
    })
}

/// A picture comes by the address it is named by, read against the page's, or
/// by the one it loads late from, and the copy reads back to the same book.
#[test]
fn a_picture_is_fetched_and_kept_in_the_copy() {
    let bytes = png(400, 300);
    for named in [
        r#"<p><img src="wave.jpg" alt="浪"></p>"#,
        r#"<figure><img class="lazyload" data-src="/a/wave.jpg" alt="浪"></figure>"#,
        r#"<p><img src="/spacer.gif" data-src="wave.jpg" alt="浪"></p>"#,
        r#"<p><a href="wave.jpg"><img src="wave.jpg" alt="浪"></a></p>"#,
    ] {
        let page = pictured(named, &[(PICTURE, &bytes)]);

        assert_eq!(shown(&page.book), ["浪"], "{named}");
        assert_eq!(page.book.images[0].bytes, bytes, "{named}");
        let again = crate::client::article::read_kept(&page.html).expect("the copy");
        assert_eq!(again.chapters[0].text, page.book.chapters[0].text);
        assert_eq!(again.images[0].bytes, bytes, "{named}");
    }
}

/// What does not come, cannot be drawn, is a mark of the site's or stands for
/// another story is left out, and the rest of the article's pictures come.
#[test]
fn what_is_not_the_articles_picture_is_left_out() {
    let (bytes, mark) = (png(400, 300), png(40, 40));
    let pictures = r#"<p><img src="gone.jpg" alt="缺"></p>
        <p><img src="drawing.svg" alt="圖"></p>
        <p><img src="mark.png" alt="標"></p>
        <div><a href="/a/other"><img src="other.jpg" alt="別"></a></div>
        <p><img src="wave.jpg" alt="浪"></p>"#;

    let page = pictured(
        pictures,
        &[
            ("https://news.example/a/drawing.svg", b"<svg/>"),
            ("https://news.example/a/mark.png", &mark),
            ("https://news.example/a/other.jpg", &bytes),
            (PICTURE, &bytes),
        ],
    );

    assert_eq!(shown(&page.book), ["浪"]);
}

/// An article none of whose pictures come is the article it was.
#[test]
fn an_article_with_no_picture_come_is_as_it_was() {
    let found = article(&page(r#"<p><img src="wave.jpg" alt="浪"></p>"#), URL).expect("one");
    let html = found.html.clone();

    let page = wait(Web::canned(&[] as &[(&str, &[u8])]).pictured(found, URL)).expect("it waits");

    assert_eq!(page.html, html);
    assert_eq!(shown(&page.book), [""; 0]);
}

/// The pictures of one article share what may be read for them.
#[test]
fn no_more_is_fetched_than_an_article_may_hold() {
    let mut large = png(400, 300);
    large.resize(MOST as usize - 1000, 0);
    let small = png(400, 300);
    assert!(small.len() > 1000);

    let page = pictured(
        r#"<p><img src="large.png" alt="大"></p><p><img src="wave.jpg" alt="浪"></p>"#,
        &[
            ("https://news.example/a/large.png", &large),
            (PICTURE, &small),
        ],
    );

    assert_eq!(shown(&page.book), ["大"]);
}

/// A large picture is kept as small as one is ever drawn, and one of too many
/// bytes as a JPEG, unless it is clear in places.
#[test]
fn a_large_picture_is_kept_small() {
    let photograph = written(&noise(1600, 800).into(), ImageFormat::Png);
    let heavy = written(&noise(500, 400).into(), ImageFormat::Png);
    let clear = written(&RgbaImage::new(1600, 800).into(), ImageFormat::Png);
    let solid = DynamicImage::from(noise(500, 400)).into_rgba8();
    let solid = written(&solid.into(), ImageFormat::Png);
    let strip = written(&noise(1800, 120).into(), ImageFormat::Png);
    assert!(heavy.len() > HEAVY);
    for (bytes, kept_as, size) in [
        (
            photograph,
            ImageFormat::Jpeg,
            (LONGEST_KEPT, LONGEST_KEPT / 2),
        ),
        (heavy, ImageFormat::Jpeg, (500, 400)),
        (solid, ImageFormat::Jpeg, (500, 400)),
        (clear, ImageFormat::Png, (LONGEST_KEPT, LONGEST_KEPT / 2)),
        // Any narrower, and it would read as a mark of the site's.
        (strip, ImageFormat::Jpeg, (1500, 100)),
    ] {
        let page = pictured(
            r#"<p><img src="wave.jpg" alt="浪"></p>"#,
            &[(PICTURE, &bytes)],
        );

        let kept = &page.book.images[0];
        assert_eq!(kept.media_type, kept_as.to_mime_type());
        assert!(kept.bytes.len() < bytes.len());
        let picture = image::load_from_memory_with_format(&kept.bytes, kept_as).expect("drawn");
        assert_eq!((picture.width(), picture.height()), size);
    }
}

/// A picture that writing again would only make longer is kept as it came.
#[test]
fn a_picture_is_not_kept_longer_than_it_came() {
    let clear = RgbaImage::from_fn(1000, 900, |x, y| {
        let dot = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(1_664_525);
        Rgba([0, 0, 0, (dot.wrapping_mul(dot | 1) >> 28) as u8])
    });
    let mut bytes = Vec::new();
    let best =
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, FilterType::NoFilter);
    clear.write_with_encoder(best).expect("a picture");
    assert!(bytes.len() > HEAVY, "{}", bytes.len());
    let again = written(&clear.into(), ImageFormat::Png);
    assert!(again.len() > bytes.len(), "{} {}", again.len(), bytes.len());

    let page = pictured(
        r#"<p><img src="wave.jpg" alt="浪"></p>"#,
        &[(PICTURE, &bytes)],
    );

    assert_eq!(page.book.images[0].bytes, bytes);
}
