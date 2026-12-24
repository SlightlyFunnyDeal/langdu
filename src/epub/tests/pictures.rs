//! A book's pictures through the export: carried with their bytes, each
//! under a name of the export's own however the book kept it.

use std::io::Cursor;

use crate::epub::read_book;
use crate::reader::{Block, BlockKind, Chapter, Image};

use super::support::{assert_same_layout, book, narrated};

/// A picture block at the end of `text`, which holds no text of its own.
fn picture(text: &str, href: &str, alt: &str) -> Block {
    Block::image(text.len()..text.len(), href, alt)
}

fn image(href: &str, media_type: &str, bytes: Vec<u8>) -> Image {
    Image {
        href: href.to_owned(),
        media_type: media_type.to_owned(),
        bytes,
    }
}

/// A picture is carried as it arrived, under the name its chapter uses.
#[test]
fn a_picture_is_carried_under_the_name_its_chapter_gives_it() {
    let text = "看圖。";
    let mut written = book(vec![Chapter {
        title: Some("圖".to_owned()),
        blocks: vec![
            Block::paragraph(0..text.len()),
            picture(text, "images/p1.png", "一張圖"),
        ],
        text: text.to_owned(),
    }]);
    written.images = vec![image(
        "images/p1.png",
        "image/png",
        vec![0x89, b'P', b'N', b'G'],
    )];

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    let BlockKind::Image { href, alt } = &read.chapters[0].blocks[1].kind else {
        panic!("the picture block is still one");
    };
    assert_eq!(alt, "一張圖");
    assert_eq!(read.images.len(), 1);
    assert_eq!(
        read.images[0].href, *href,
        "the block names the picture the book carries"
    );
    assert_eq!(read.images[0].bytes, written.images[0].bytes);
    assert_eq!(read.chapters[0].text, written.chapters[0].text);
}

/// A book kept under a package directory other than the export's, as a
/// conversion that writes `OPS/` does, comes back showing the same pictures
/// in the same places, though under the export's paths. Two pictures whose
/// paths end in the same name stay two, since the archive keeps them side by
/// side however deep they sat before.
#[test]
fn a_picture_from_another_package_directory_survives() {
    let text = "看地圖。";
    let mut written = book(vec![Chapter {
        title: Some("地圖".to_owned()),
        blocks: vec![
            Block::paragraph(0..text.len()),
            picture(text, "/OPS/images/map001.jpg", "北方"),
            picture(text, "/OPS/art/map001.jpg", "南方"),
        ],
        text: text.to_owned(),
    }]);
    written.images = vec![
        image("/OPS/images/map001.jpg", "image/jpeg", vec![1]),
        image("/OPS/art/map001.jpg", "image/jpeg", vec![2]),
    ];

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    assert_same_layout(&written, &read);
}
