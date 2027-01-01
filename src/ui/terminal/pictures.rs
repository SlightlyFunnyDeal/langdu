//! A page's pictures in the terminal's own pixels, over the half-blocks the
//! page has them in.

use std::io::{self, Stdout, Write};

use bevy_app::App;
use bevy_ecs::prelude::{IntoScheduleConfigs, Res, ResMut, Resource};
use image::DynamicImage;
use image::imageops::{FilterType, resize};
use plurimus::ratatui_core::backend::Backend;
use plurimus::ratatui_core::buffer::{Buffer, CellDiffOption};
use plurimus::ratatui_core::layout::{Rect, Size};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_crossterm::CrosstermBackend;
use plurimus::render::{
    TerminalContext, TerminalRenderApp, TerminalRenderAppExt, TerminalRenderSystems,
};
use plurimus::terminal::TerminalCursor;
use ratatui_image::errors::Errors;
use ratatui_image::picker::ProtocolType;
use ratatui_image::protocol::Protocol;
use ratatui_image::protocol::iterm2::Iterm2;
use ratatui_image::protocol::kitty::Kitty;
use ratatui_image::protocol::sixel::Sixel;
use ratatui_image::{FontSize, Image};

use super::asking::{Format, cell_now};
use crate::ui::reading::pictures::DrawnPicture;
use crate::ui::reading::pictures::uncovered::{Uncovered, add_uncovered};

/// What a sixel starts with, and an iTerm2 picture.
const STARTS: [&str; 2] = ["\x1bP", "\x1b]1337"];

/// The pictures encoded for the terminal, each as long as it is on the screen.
#[derive(Resource)]
struct Encoding {
    format: Format,
    /// A cell in pixels, as it was when `screen` was the terminal's size.
    cell: FontSize,
    screen: Rect,
    /// Nothing for one the terminal cannot be given.
    encoded: Vec<(DrawnPicture, Option<Protocol>)>,
    /// What the next of kitty's pictures is called, which it keeps them by.
    next: u32,
}

/// Draws the page's pictures as `format` has them, on cells of `cell` pixels.
pub fn add_pictures(app: &mut App, (format, cell): (Format, FontSize)) {
    add_uncovered(app);
    app.sub_app_mut(TerminalRenderApp)
        .insert_resource(Encoding::new(format, cell));
    app.add_terminal_systems(
        TerminalRenderSystems::Cleanup,
        draw_over::<Stdout>.run_if(|uncovered: Res<Uncovered>| !uncovered.due().is_empty()),
    );
}

/// Draws what became whole with the frame just presented. A picture that
/// cannot be written is left in its half-blocks until it is next whole.
fn draw_over<W: Write + Send + Sync + 'static>(
    uncovered: Res<Uncovered>,
    cursor: Res<TerminalCursor>,
    mut encoding: ResMut<Encoding>,
    mut terminal: ResMut<TerminalContext<CrosstermBackend<W>>>,
) {
    if encoding.screen != uncovered.screen() {
        encoding.resized(uncovered.screen(), cell_now());
    }
    encoding.encode(uncovered.whole());
    let drawn = encoding.write(uncovered.due(), *cursor, &mut terminal.backend);
    if let Err(why) = drawn {
        tracing::warn!(%why, "a picture was not written to the terminal");
    }
}

impl Encoding {
    const fn new(format: Format, cell: FontSize) -> Self {
        Self {
            format,
            cell,
            screen: Rect::ZERO,
            encoded: Vec::new(),
            next: 1,
        }
    }

    /// Takes the terminal as it is at another size, which a change of its
    /// font makes it too.
    fn resized(&mut self, screen: Rect, cell: Option<FontSize>) {
        self.screen = screen;
        self.cell = cell.unwrap_or(self.cell);
        self.encoded.clear();
    }

    /// Encodes each of `whole` not yet encoded, and lets go of every other.
    fn encode(&mut self, whole: &[DrawnPicture]) {
        self.encoded.retain(|(picture, _)| whole.contains(picture));
        for picture in whole {
            if self.encoded.iter().any(|(held, _)| held == picture) {
                continue;
            }
            let encoded = self
                .encoding_of(picture)
                .inspect_err(|why| tracing::warn!(%why, "a picture was not encoded"))
                .ok()
                .filter(|encoded| self.format.takes(encoded));
            self.encoded.push((picture.clone(), encoded));
        }
    }

    /// `picture` scaled to its cells' pixels, and encoded.
    fn encoding_of(&mut self, picture: &DrawnPicture) -> Result<Protocol, Errors> {
        let Rect { width, height, .. } = picture.area;
        let across = u32::from(width) * u32::from(self.cell.width);
        let down = u32::from(height) * u32::from(self.cell.height);
        let pixels = resize(&*picture.pixels, across, down, FilterType::Triangle);
        let pixels = DynamicImage::ImageRgba8(pixels);
        let size = Size::new(width, height);
        Ok(match self.format.protocol {
            ProtocolType::Kitty => {
                let id = self.next;
                self.next = self.next.wrapping_add(1).max(1);
                Protocol::Kitty(Kitty::new(pixels, size, id, false, false, false)?)
            }
            ProtocolType::Iterm2 => {
                let mut iterm2 = Iterm2::new(pixels, size, false)?;
                leave_what_is_under(&mut iterm2.data);
                Protocol::ITerm2(iterm2)
            }
            ProtocolType::Sixel | ProtocolType::Halfblocks => {
                let mut sixel = Sixel::new(pixels, size, false)?;
                leave_what_is_under(&mut sixel.data);
                Protocol::Sixel(sixel)
            }
        })
    }

    /// Writes each of `due` over its cells, and puts a cursor that shows back
    /// at `cursor`, from where writing left it.
    fn write<W: Write>(
        &self,
        due: &[DrawnPicture],
        cursor: TerminalCursor,
        backend: &mut CrosstermBackend<W>,
    ) -> io::Result<()> {
        for picture in due {
            let held = self.encoded.iter().find(|(held, _)| held == picture);
            let Some((_, Some(encoded))) = held else {
                continue;
            };
            let mut cells = Buffer::empty(picture.area);
            Image::new(encoded).render(picture.area, &mut cells);
            let positioned = picture.area.positions().zip(&cells.content);
            let written = positioned
                .filter(|(_, cell)| cell.diff_option != CellDiffOption::Skip)
                .map(|(position, cell)| (position.x, position.y, cell));
            backend.draw(written)?;
        }
        if let Some(cell) = cursor.cell {
            backend.set_cursor_position(cell)?;
        }
        Backend::flush(backend)
    }
}

impl Format {
    /// Whether the terminal takes `encoded` at its length.
    fn takes(&self, encoded: &Protocol) -> bool {
        let length = match encoded {
            Protocol::Sixel(sixel) => sixel.data.len(),
            Protocol::ITerm2(iterm2) => iterm2.data.len(),
            // Sent in parts, and drawn by cells of its own.
            Protocol::Kitty(_) | Protocol::Halfblocks(_) => 0,
        };
        self.most.is_none_or(|most| length <= most)
    }
}

/// Cuts from `sequence` what comes before the picture itself: it blanks the
/// cells under it, and tmux shows those where it drops a picture something
/// covers.
fn leave_what_is_under(sequence: &mut String) {
    if let Some(start) = STARTS.iter().find_map(|starts| sequence.find(starts)) {
        sequence.drain(..start);
    }
}

#[cfg(test)]
mod tests;
