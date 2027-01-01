use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use bevy_app::App;
use bevy_input::keyboard::Key;
use image::Rgba;
use plurimus::ratatui_core::layout::Position;

use super::*;
use crate::ui::reading::pictures::tests::{book_showing, decoded, halved};
use crate::ui::test_harness::{headless_book_app, run_command, settle};
use plurimus::testing::press_key;

/// What was written to the terminal, which a test reads past the backend.
#[derive(Debug, Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("one thread").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Written {
    /// What was written since this was last asked.
    fn taken(&self) -> String {
        let bytes = std::mem::take(&mut *self.0.lock().expect("one thread"));
        String::from_utf8(bytes).expect("sequences are text")
    }
}

/// The reader on a page showing a picture, in a terminal drawing as
/// `protocol` on cells of 8 by 16 pixels, and what that is given.
fn drawn_as(protocol: ProtocolType, most: Option<usize>, bytes: Vec<u8>) -> (App, Written) {
    let written = Written::default();
    let mut app = headless_book_app(Some(book_showing(bytes)));
    let backend = CrosstermBackend::new(written.clone());
    app.sub_app_mut(TerminalRenderApp)
        .insert_resource(TerminalContext::new(backend));
    add_pictures::<Written>(&mut app, (Format { protocol, most }, CELL));
    decoded(&mut app);
    (app, written)
}

const CELL: FontSize = FontSize::new(8, 16);
const SIXEL: Format = Format {
    protocol: ProtocolType::Sixel,
    most: None,
};

/// The pictures whole on the screen.
fn whole(app: &App) -> &[DrawnPicture] {
    let render = app.sub_app(TerminalRenderApp).world();
    render.resource::<Uncovered>().whole()
}

/// A sixel is written once, at the picture's first cell, with nothing before
/// it that blanks the cells under it, and again when what covered it closes.
#[test]
fn a_sixel_is_written_over_the_half_blocks_and_again_once_uncovered() {
    let (mut app, written) = drawn_as(ProtocolType::Sixel, None, halved(560, 240));
    let first = written.taken();
    let (before, _) = first.split_once("\x1bP").expect("a sixel");
    let Rect { x, y, .. } = whole(&app)[0].area;
    assert_eq!(before, format!("\x1b[{};{}H", y + 1, x + 1));
    assert_eq!(first.matches("\x1bP").count(), 1);

    settle(&mut app);
    assert_eq!(written.taken(), "", "nothing changed");

    run_command(&mut app, "help-open");
    settle(&mut app);
    assert_eq!(written.taken(), "", "help covers it");

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert_eq!(written.taken().matches("\x1bP").count(), 1);
}

/// Each terminal is given pictures in its own way, an iTerm2 one without
/// blanking its cells; kitty's pixels are sent once, its cells every time.
#[test]
fn iterm2_and_kitty_are_written_as_they_are_read() {
    let (_, written) = drawn_as(ProtocolType::Iterm2, None, halved(80, 48));
    let first = written.taken();
    let (before, after) = first.split_once("\x1b]1337;File=").expect("a picture");
    assert!(!before.contains('X'), "{before:?} blanks cells");
    assert!(after.contains("width=80px;height=48px"), "{after:.80}");

    let (mut app, written) = drawn_as(ProtocolType::Kitty, None, halved(560, 240));
    let first = written.taken();
    assert!(first.contains("\x1b_G"), "the pixels are sent");
    assert!(first.contains('\u{10EEEE}'), "and drawn by cells");
    run_command(&mut app, "help-open");
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    let again = written.taken();
    assert!(!again.contains("\x1b_G"), "the pixels are sent again");
    assert!(again.contains('\u{10EEEE}'));
}

/// A picture longer than the terminal takes is left in its half-blocks.
#[test]
fn a_picture_past_what_the_terminal_takes_is_not_written() {
    let (_, written) = drawn_as(ProtocolType::Sixel, Some(200), halved(560, 240));

    assert!(!written.taken().contains("\x1bP"));
}

/// Another size of cell is another size of picture, encoded again.
#[test]
fn a_picture_is_encoded_again_for_another_size_of_cell() {
    let (app, _) = drawn_as(ProtocolType::Sixel, None, halved(80, 48));
    let mut encoding = Encoding::new(SIXEL, CELL);
    let mut sized = |cell| {
        encoding.resized(Rect::ZERO, cell);
        encoding.encode(whole(&app));
        let Some((_, Some(Protocol::Sixel(sixel)))) = encoding.encoded.first() else {
            panic!("a sixel was encoded");
        };
        sixel.data.contains("\"1;1;160;96")
    };

    assert!(!sized(None));
    assert!(sized(Some(FontSize::new(16, 32))));
}

/// Writing a picture leaves the terminal's cursor beside it, and a field
/// being typed in shows its own.
#[test]
fn a_cursor_that_shows_is_put_back() {
    let (app, _) = drawn_as(ProtocolType::Sixel, None, halved(80, 48));
    let mut encoding = Encoding::new(SIXEL, CELL);
    encoding.encode(whole(&app));
    let written = Written::default();
    let mut backend = CrosstermBackend::new(written.clone());

    let cursor = TerminalCursor::at(Position::new(4, 2));
    (encoding.write(whole(&app), cursor, &mut backend)).expect("written");

    assert!(written.taken().ends_with("\x1b[3;5H"));
}

/// The pixels the terminal is given are the picture's own, not its
/// half-blocks': more colours than those two halves hold.
#[test]
fn what_is_written_is_the_picture() {
    let (app, written) = drawn_as(ProtocolType::Sixel, None, halved(80, 48));
    let pixels = &whole(&app)[0].pixels;

    assert_eq!(pixels.dimensions(), (80, 48));
    assert_eq!(pixels.get_pixel(39, 0), &Rgba([255, 0, 0, 255]));
    assert_eq!(pixels.get_pixel(40, 0), &Rgba([0, 0, 255, 255]));
    assert!(written.taken().contains("\"1;1;80;48"));
}

/// Kitty enlarges a picture to its cells itself, so it is sent no more pixels
/// than the picture has; one too large is shrunk for it.
#[test]
fn kitty_is_sent_no_more_pixels_than_a_picture_has() {
    let (app, _) = drawn_as(ProtocolType::Sixel, None, halved(80, 48));
    let kitty = Format {
        protocol: ProtocolType::Kitty,
        most: None,
    };
    for (cell, pixels) in [
        (FontSize::new(20, 40), "s=80,v=48,"),
        (FontSize::new(4, 8), "s=40,v=24,"),
    ] {
        let mut encoding = Encoding::new(kitty, cell);
        encoding.encode(whole(&app));
        let written = Written::default();
        let mut backend = CrosstermBackend::new(written.clone());
        let hidden = TerminalCursor::default();
        (encoding.write(whole(&app), hidden, &mut backend)).expect("written");

        let sent = written.taken();
        assert!(sent.contains(pixels), "{sent:.120}");
    }
}
