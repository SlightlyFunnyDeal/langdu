mod arriving;
mod resting;
mod turning;
mod uncovered;

use std::io::Cursor;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use crate::client::settings::Setting;
use crate::reader::{Block, Book, Chapter, Image};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use plurimus::ratatui_core::style::Color;
use plurimus::terminal::TerminalSize;

use super::uncovered::Shown;
use super::{CellShape, Decoded, Decoding, LONGEST_KEPT, Pictures, decode, size_of};
use crate::ui::book::opened::Opened;
use crate::ui::test_harness::{change_setting, headless_book_app, run_command, settle, until_gone};
use plurimus::testing::{composed_buffer, composed_frame};

const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

/// `picture` as a PNG file.
fn encoded(picture: RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(picture)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .expect("a PNG encodes");
    bytes
}

/// A picture of `width` by `height` pixels all in `color`, as a PNG file.
fn png(width: u32, height: u32, color: Rgba<u8>) -> Vec<u8> {
    encoded(RgbaImage::from_pixel(width, height, color))
}

/// A picture of `width` by `height` pixels, red on its left half and blue
/// on its right, as a PNG file.
pub(crate) fn halved(width: u32, height: u32) -> Vec<u8> {
    encoded(RgbaImage::from_fn(width, height, |x, _| {
        if x < width / 2 { RED } else { BLUE }
    }))
}

/// A chapter of `text` and the picture after it.
pub(crate) fn chapter_with(text: &str, href: &str) -> Chapter {
    let mut chapter = Chapter::from_text(text.to_owned());
    chapter.blocks.push(picture_at(href, text.len()));
    chapter
}

/// A chapter of one sentence and the picture after it.
fn chapter_showing(href: &str) -> Chapter {
    chapter_with("今天天氣很好。", href)
}

/// A picture the book carries, as its manifest would name it.
fn carried(href: &str, bytes: Vec<u8>) -> Image {
    Image {
        href: href.to_owned(),
        media_type: "image/png".to_owned(),
        bytes,
    }
}

/// A book of one chapter showing the picture `bytes` hold.
pub(crate) fn book_showing(bytes: Vec<u8>) -> Book {
    Book {
        chapters: vec![chapter_showing("plate.png")],
        images: vec![carried("plate.png", bytes)],
        ..Book::default()
    }
}

/// Puts a decoding of the open chapter's pictures in place of the thread,
/// and answers the sending half, for a test to send what the thread would.
pub(crate) fn hearing(app: &mut bevy_app::App) -> Sender<Decoded> {
    let (says, heard) = channel();
    app.insert_resource(Decoding {
        heard: Mutex::new(heard),
    });
    says
}

/// Takes back the pixels of the picture at `href`, as though they had not
/// yet arrived.
pub(crate) fn not_yet_arrived(app: &mut bevy_app::App, href: &str) -> RgbaImage {
    let held = &mut app.world_mut().resource_mut::<Pictures>().held;
    Arc::unwrap_or_clone(held.remove(href).expect("the picture was decoded"))
}

/// Ticks until the open chapter's pictures have been decoded.
pub(crate) fn decoded(app: &mut bevy_app::App) {
    until_gone::<Decoding>(app);
}

fn held(app: &bevy_app::App, href: &str) -> bool {
    app.world().resource::<Pictures>().get(href).is_some()
}

/// A picture is drawn in its own shape, whatever shape the screen's cells
/// have.
#[test]
fn a_picture_keeps_its_shape_on_cells_of_any_shape() {
    let mut app = headless_book_app(Some(book_showing(png(320, 320, RED))));
    decoded(&mut app);
    for (tall, cells) in [(2.0, (40, 20)), (24.0 / 9.0, (40, 15))] {
        app.insert_resource(CellShape::of(tall).expect("a cell"));
        settle(&mut app);

        let Shown(shown) = app.world().resource::<Shown>();
        let area = shown[0].area;
        assert_eq!((area.width, area.height), cells, "{tall}");
    }
    for none in [0.0, f32::NAN, f32::INFINITY] {
        assert_eq!(CellShape::of(none), None);
    }
}

/// A picture that is clear in places is laid on the ground once, however many
/// sizes it is drawn at, and so are its pixels held once.
#[test]
fn a_clear_picture_is_held_once_at_every_size() {
    let mut app = headless_book_app(Some(book_showing(png(320, 320, Rgba([0, 0, 0, 0])))));
    decoded(&mut app);
    let mut pixels = Vec::new();
    for tall in [2.0, 3.0] {
        app.insert_resource(CellShape::of(tall).expect("a cell"));
        settle(&mut app);
        let Shown(shown) = app.world().resource::<Shown>();
        pixels.push((shown[0].area.height, Arc::clone(&shown[0].pixels)));
    }

    assert_ne!(pixels[0].0, pixels[1].0);
    assert!(Arc::ptr_eq(&pixels[0].1, &pixels[1].1));
}

/// Its header gives the size a picture is laid out by, which is the size
/// its pixels decode at.
#[test]
fn a_picture_is_sized_by_its_header_and_decodes_at_that_size() {
    let bytes = png(3, 2, RED);
    let pixels = decode(&bytes).expect("a PNG is drawn");

    assert_eq!(size_of(&bytes), Some((3, 2)));
    assert_eq!(pixels.dimensions(), (3, 2));
    assert_eq!(pixels.get_pixel(2, 1), &RED);
}

/// A large picture is kept smaller but laid out by the size it was stored
/// at, so shrinking what is held never shrinks it on the page.
#[test]
fn a_large_picture_is_kept_small_but_laid_out_at_its_size() {
    let bytes = png(1500, 10, RED);
    let pixels = decode(&bytes).expect("a PNG is drawn");

    assert_eq!(size_of(&bytes), Some((1500, 10)));
    assert_eq!(pixels.width(), LONGEST_KEPT);
}

#[test]
fn what_cannot_be_drawn_is_neither_sized_nor_decoded() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;

    for bytes in [&svg[..], b"not a picture"] {
        assert!(size_of(bytes).is_none());
        assert!(decode(bytes).is_none());
    }
}

/// Only the open chapter's pictures are held, so a book's others cost
/// nothing until their chapter opens.
#[test]
fn only_the_open_chapters_pictures_are_held() {
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter_showing("one.png"), chapter_showing("two.png")],
        images: vec![
            carried("one.png", png(4, 4, RED)),
            carried("two.png", png(4, 4, RED)),
        ],
        ..Book::default()
    }));
    decoded(&mut app);
    assert!(held(&app, "one.png"));
    assert!(!held(&app, "two.png"));

    run_command(&mut app, "chapter-next");
    decoded(&mut app);

    assert!(!held(&app, "one.png"));
    assert!(held(&app, "two.png"));
}

#[test]
fn pictures_turned_off_are_let_go_and_turned_on_come_back() {
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter_showing("one.png")],
        images: vec![carried("one.png", png(4, 4, RED))],
        ..Book::default()
    }));
    decoded(&mut app);

    change_setting(&mut app, &Setting::Pictures(false));
    assert!(!held(&app, "one.png"));
    change_setting(&mut app, &Setting::Pictures(true));
    decoded(&mut app);
    assert!(held(&app, "one.png"));
}

/// Another book may keep other pixels at the same `href`, so what one
/// book held is neither kept nor drawn for the next, even at the same size.
#[test]
fn a_picture_held_for_one_book_is_not_kept_for_the_next() {
    let mut app = pictured_app(png(80, 48, RED));

    app.insert_resource(Opened::opened_at(book_showing(png(80, 48, BLUE)), 0));
    decoded(&mut app);

    let picture = app.world().resource::<Pictures>().get("plate.png");
    let pixel = picture.expect("the picture is held").get_pixel(0, 0);
    assert_eq!(pixel, &BLUE);
    assert_eq!(drawn_colours(&app), [Color::Rgb(0, 0, 255)]);
}

/// Every cell drawn as an upper half-block: where it is, and its upper and
/// lower colours.
fn halfblocks(app: &bevy_app::App) -> Vec<(u16, u16, Color, Color)> {
    let buffer = composed_buffer(app);
    buffer
        .area
        .positions()
        .filter_map(|position| {
            let cell = buffer.cell(position)?;
            (cell.symbol() == "▀").then_some((position.x, position.y, cell.fg, cell.bg))
        })
        .collect()
}

/// The colour of every cell the picture is drawn in, upper and lower.
fn drawn_colours(app: &bevy_app::App) -> Vec<Color> {
    let cells = halfblocks(app);
    assert!(!cells.is_empty(), "the picture is drawn");
    let mut colours: Vec<Color> = cells.iter().flat_map(|cell| [cell.2, cell.3]).collect();
    colours.dedup();
    colours
}

fn pictured_app(bytes: Vec<u8>) -> bevy_app::App {
    let mut app = headless_book_app(Some(book_showing(bytes)));
    decoded(&mut app);
    app
}

/// A picture is drawn in half-blocks over the cells the page gave it, a
/// pixel to each half: red on its left and blue on its right, in place of
/// its mark.
#[test]
fn a_picture_is_drawn_in_halfblocks_where_its_mark_stood() {
    let app = pictured_app(halved(80, 48));

    let cells = halfblocks(&app);
    assert_eq!(cells.len(), 10 * 3, "ten cells across, three down");
    let left = cells.iter().map(|cell| cell.0).min().expect("a cell");
    let right = cells.iter().map(|cell| cell.0).max().expect("a cell");
    for (x, _, upper, lower) in &cells {
        let expected = match *x {
            x if x == left => Some(Color::Rgb(255, 0, 0)),
            x if x == right => Some(Color::Rgb(0, 0, 255)),
            _ => None,
        };
        if let Some(color) = expected {
            assert_eq!((*upper, *lower), (color, color), "at column {x}");
        }
    }
    assert!(!composed_frame(&app).contains("〔圖〕"));
}

#[test]
fn pictures_turned_off_are_drawn_as_their_marks() {
    let mut app = pictured_app(halved(80, 48));

    change_setting(&mut app, &Setting::Pictures(false));

    assert_eq!(halfblocks(&app), []);
    assert!(composed_frame(&app).contains("〔圖〕封面"));
}

/// A picture taller than the page is drawn at the height the page leaves
/// it, and drawn again at the new height when a resize gives it more.
///
/// A page of nothing but a picture holds no word, so the focus on the
/// chapter's first word turns past it; the page is turned back to by hand.
#[test]
fn a_resize_draws_a_tall_picture_again_at_its_new_size() {
    let mut chapter = chapter_showing("plate.png");
    let picture = chapter.blocks.pop().expect("the picture block");
    chapter.blocks.insert(
        0,
        Block {
            span: 0..0,
            ..picture
        },
    );
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter],
        images: vec![carried("plate.png", halved(1600, 1600))],
        ..Book::default()
    }));
    let drawn_on_its_page = |app: &mut bevy_app::App| {
        decoded(app);
        run_command(app, "page-previous");
        settle(app);
        halfblocks(app).len()
    };
    let before = drawn_on_its_page(&mut app);

    app.insert_resource(TerminalSize::new(120, 40));
    let after = drawn_on_its_page(&mut app);

    assert!(before > 0 && after > before, "{before} cells, then {after}");
}

/// The picture `href` names, standing at `at`.
fn picture_at(href: &str, at: usize) -> Block {
    Block::image(at..at, href, "封面")
}
