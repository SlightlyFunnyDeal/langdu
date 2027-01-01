//! A picture's own pixels are due while nothing covers its half-blocks.

use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::TerminalRenderApp;

use super::*;
use crate::ui::reading::pictures::uncovered::{Uncovered, add_uncovered};
use crate::ui::test_harness::press_key;

/// The reader on a page whose picture is as tall as the page lets it be,
/// with what is uncovered being worked out.
fn watched(bytes: Vec<u8>) -> App {
    let mut app = headless_book_app(Some(book_showing(bytes)));
    add_uncovered(&mut app);
    decoded(&mut app);
    app
}

fn uncovered(app: &App) -> &Uncovered {
    app.sub_app(TerminalRenderApp).world().resource()
}

/// The cells of the pictures due with the last frame.
fn due(app: &App) -> Vec<Rect> {
    let due = uncovered(app).due().iter();
    due.map(|picture| picture.area).collect()
}

/// It is due on the cells its half-blocks are drawn on, with the frame it
/// arrives in and no other.
#[test]
fn a_picture_is_due_once_over_its_own_cells() {
    let mut app = watched(halved(80, 48));
    let pixels = not_yet_arrived(&mut app, "plate.png");
    settle(&mut app);
    let says = hearing(&mut app);
    says.send(("plate.png".to_owned(), pixels)).expect("heard");
    settle(&mut app);
    let cells = halfblocks(&app);
    let (x, y, ..) = *cells.first().expect("the picture is drawn");

    assert_eq!(due(&app), [Rect::new(x, y, 10, 3)]);
    settle(&mut app);
    assert_eq!(due(&app), []);
    assert_eq!(uncovered(&app).whole().len(), 1);
}

/// What opens over a part of it leaves it in half-blocks until that closes.
#[test]
fn a_picture_covered_in_part_is_not_whole() {
    let mut app = watched(halved(560, 240));
    let drawn = halfblocks(&app).len();

    run_command(&mut app, "help-open");
    settle(&mut app);
    let left = halfblocks(&app).len();
    assert!(0 < left && left < drawn, "help covers {left} of {drawn}");
    assert_eq!(uncovered(&app).whole(), []);

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert_eq!(uncovered(&app).whole().len(), 1);
}

/// A screen of another size is cleared before it is drawn, so what was on it
/// is due again though its cells stay as they were.
#[test]
fn a_picture_is_due_again_on_a_screen_of_another_size() {
    let mut app = watched(halved(80, 48));
    settle(&mut app);
    assert_eq!(due(&app), []);

    let was = *app.world().resource::<TerminalSize>();
    app.insert_resource(TerminalSize::new(was.cols, was.rows + 1));
    settle(&mut app);

    assert_eq!(due(&app).len(), 1);
}

/// Another picture over the same cells is due, though no other cell moved.
#[test]
fn another_picture_in_its_place_is_due() {
    let mut app = watched(png(80, 48, RED));
    settle(&mut app);

    app.insert_resource(Opened::opened_at(book_showing(png(80, 48, BLUE)), 0));
    let mut came = 0;
    for _ in 0..200 {
        settle(&mut app);
        came += due(&app).len();
        if came > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let pixel = uncovered(&app).due()[0].pixels.get_pixel(0, 0);
    assert_eq!(pixel, &BLUE);
}

/// Where a picture is clear it is laid on the page's ground, so that each of
/// its cells is drawn, and none shows half-blocks through its pixels.
#[test]
fn a_clear_picture_is_laid_on_the_ground() {
    let app = watched(png(80, 48, Rgba([0, 0, 0, 0])));

    let picture = &uncovered(&app).whole()[0];
    let theme = app.world().resource::<crate::ui::chrome::theme::Theme>();
    let ground = theme.ground.expect("the theme has one").bg;
    let Rgba([red, green, blue, alpha]) = *picture.pixels.get_pixel(0, 0);
    assert_eq!((Color::Rgb(red, green, blue), alpha), (ground, 255));
    assert_eq!(halfblocks(&app).len(), 30);
}
