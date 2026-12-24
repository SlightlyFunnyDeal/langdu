//! What the presenter would have drawn: the composed frame, read as
//! symbols, as style letters, or cell by cell.

use bevy_app::App;
use plurimus::ratatui_core::buffer::{Buffer, Cell};
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::{Color, Modifier, Style};
use plurimus::render::{FrameBuffer, TerminalRenderApp};
use plurimus::widget::UiArea;

use crate::ui::chrome::layout::{Slot, fixed};
use crate::ui::reading::page::View;
use crate::ui::reading::state::Reading;

/// The app's composed frame, one line of cell symbols per row.
///
/// A wide glyph fills two cells, and what the second one holds depends on
/// who drew it: the page writes the empty symbol that marks a continuation,
/// so its Chinese reads unbroken, while ratatui's own widgets leave a space
/// there, so theirs reads with a gap between each character.
pub fn composed_frame(app: &App) -> String {
    let buffer = frame_buffer(app);
    rows_in(buffer, buffer.area).join("\n")
}

/// The bottom row of the composed frame: the hints.
///
/// # Panics
///
/// If the frame has no rows, which a harness frame never is.
pub fn last_row(app: &App) -> String {
    composed_frame(app)
        .lines()
        .last()
        .expect("a frame has rows")
        .to_owned()
}

/// The row of `frame` that `said` is on.
///
/// # Panics
///
/// If no row has it, printing the frame.
pub fn line_with<'a>(frame: &'a str, said: &str) -> &'a str {
    let line = frame.lines().find(|line| line.contains(said));
    line.unwrap_or_else(|| panic!("no {said} in:\n{frame}"))
}

/// The frame the presenter would have written, straight out of the render
/// sub-app.
pub fn frame_buffer(app: &App) -> &Buffer {
    &app.sub_app(TerminalRenderApp)
        .world()
        .resource::<FrameBuffer>()
        .0
}

/// The symbol the composed frame holds at the cell `(x, y)`.
pub fn symbol_at(app: &App, x: u16, y: u16) -> &str {
    frame_buffer(app).cell((x, y)).map_or("", Cell::symbol)
}

/// Where the app placed the widget in `slot`.
pub fn placed_at(app: &App, slot: Slot) -> Rect {
    let mut slots = app
        .world()
        .try_query::<(&Slot, &UiArea)>()
        .expect("slots are spawned");
    slots
        .iter(app.world())
        .find(|(placed, _)| **placed == slot)
        .map(|(_, area)| fixed(*area))
        .expect("the slot is spawned")
}

/// The cells of the composed frame the page itself is drawn on, one line
/// per row, which is what a test about the layout means by the frame: the
/// chrome around it is not the page.
pub fn page_rows(app: &App) -> Vec<String> {
    let buffer = frame_buffer(app);
    rows_in(buffer, placed_at(app, Slot::Page).intersection(buffer.area))
}

/// The same cells as style letters, for a test about what is marked
/// rather than about what is written.
pub fn styled_page_rows(app: &App) -> Vec<String> {
    styled_rows(app, placed_at(app, Slot::Page))
}

/// What the page marks the character at `byte` with: its colour and its
/// modifiers, apart from the reset the buffer patches into every cell.
pub fn page_mark_at(app: &App, byte: usize) -> (Option<Color>, Modifier) {
    let style = page_style_at(app, byte);
    let coloured = style.fg.filter(|colour| *colour != Color::Reset);
    (coloured, style.add_modifier)
}

/// What a theme's style says by the same reading.
pub fn mark_of(style: Style) -> (Option<Color>, Modifier) {
    (style.fg, style.add_modifier)
}

/// The style the page draws the character at `byte` in.
fn page_style_at(app: &App, byte: usize) -> Style {
    let area = placed_at(app, Slot::Page);
    let flow = app.world().resource::<crate::ui::reading::page::Flow>();
    let pages = app.world().resource::<crate::ui::reading::page::Pages>();
    let view = app.world().resource::<View>();
    let reading = app.world().resource::<Reading>();
    let shown = pages.get(view.index()).expect("a page on screen");
    let glyph =
        crate::ui::reading::layout::glyphs(reading.document().text(), shown, flow.orientation())
            .into_iter()
            .find(|glyph| glyph.byte == Some(byte))
            .expect("the byte is drawn on this page");
    let buffer = frame_buffer(app);
    buffer
        .cell((area.x + glyph.position.x, area.y + glyph.position.y))
        .expect("a drawn cell")
        .style()
}

/// The cells of `area` as a grid of style letters, `.` for the default
/// style and a letter per distinct style beyond it.
fn styled_rows(app: &App, area: Rect) -> Vec<String> {
    let buffer = frame_buffer(app);
    let area = area.intersection(buffer.area);
    let mut legend: Vec<Style> = Vec::new();
    (area.top()..area.bottom())
        .map(|y| {
            (area.left()..area.right())
                .filter_map(|x| buffer.cell((x, y)))
                .map(|cell| style_letter(cell.style(), &mut legend))
                .collect()
        })
        .collect()
}

fn style_letter(style: Style, legend: &mut Vec<Style>) -> char {
    if style == Style::default() {
        return '.';
    }
    let index = legend
        .iter()
        .position(|known| *known == style)
        .unwrap_or_else(|| {
            legend.push(style);
            legend.len() - 1
        });
    char::from(b'a' + u8::try_from(index % 26).unwrap_or(0))
}

fn rows_in(buffer: &Buffer, area: Rect) -> Vec<String> {
    (area.top()..area.bottom())
        .map(|y| {
            (area.left()..area.right())
                .filter_map(|x| buffer.cell((x, y)))
                .map(Cell::symbol)
                .collect()
        })
        .collect()
}
