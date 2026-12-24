//! Pictures arriving from the thread that decodes them: drawn without
//! laying the page out again, kept only while their chapter names them,
//! and a picture that never arrives laid out as absent.

use crate::ui::reading::page::Pages;
use crate::ui::reading::pictures::PictureSizes;
use crate::ui::test_harness::touched;

use super::*;

/// Until its pixels arrive a picture's box is left blank, and when they
/// do they are drawn without laying the page out again: only the sizes
/// lay it out, and those were read when the chapter opened.
#[test]
fn pixels_arriving_are_drawn_without_laying_the_page_out_again() {
    let mut app = pictured_app(png(80, 48, RED));
    let pixels = not_yet_arrived(&mut app, "plate.png");
    settle(&mut app);
    assert!(halfblocks(&app).is_empty(), "drawn before it arrived");
    assert!(
        !composed_frame(&app).contains("〔圖〕"),
        "its mark stands in"
    );
    let laid = touched::<Pages>(&app);

    let says = hearing(&mut app);
    says.send(("plate.png".to_owned(), pixels)).expect("heard");
    settle(&mut app);

    assert_eq!(drawn_colours(&app), [Color::Rgb(255, 0, 0)]);
    assert_eq!(touched::<Pages>(&app), laid, "the page was laid out again");
}

/// A picture that arrives after its chapter was left is not kept.
#[test]
fn a_picture_arriving_for_a_chapter_left_is_not_kept() {
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter_showing("one.png"), chapter_showing("two.png")],
        images: vec![
            carried("one.png", png(4, 4, RED)),
            carried("two.png", png(4, 4, RED)),
        ],
        ..Book::default()
    }));
    decoded(&mut app);
    run_command(&mut app, "chapter-next");
    decoded(&mut app);

    let says = hearing(&mut app);
    let late = RgbaImage::from_pixel(4, 4, BLUE);
    says.send(("one.png".to_owned(), late)).expect("heard");
    settle(&mut app);

    assert!(!held(&app, "one.png"));
    assert!(held(&app, "two.png"));
}

/// A picture whose header reads but whose pixels do not is laid out as
/// absent, its mark in its place, once the thread is done without it.
#[test]
fn a_picture_whose_pixels_do_not_decode_is_laid_out_as_absent() {
    let mut broken = png(80, 48, RED);
    broken.truncate(broken.len() - 20);
    assert!(size_of(&broken).is_some(), "the header still reads");
    assert!(decode(&broken).is_none(), "the pixels do not");

    let mut app = headless_book_app(Some(book_showing(broken)));
    decoded(&mut app);

    assert!(
        app.world()
            .resource::<PictureSizes>()
            .get("plate.png")
            .is_none()
    );
    assert_eq!(halfblocks(&app), []);
    assert!(composed_frame(&app).contains("〔圖〕封面"));
}
