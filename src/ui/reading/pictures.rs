//! The open chapter's pictures: each one's size, read from its header for
//! the page to lay out, and its pixels, decoded once on a thread of their
//! own for the page to draw when they arrive.

pub mod uncovered;

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

use crate::client::article::LONGEST_KEPT;
use crate::client::background;
use crate::client::wake;
use crate::reader::BlockKind;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Local, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use image::imageops::{FilterType, overlay, resize};
use image::{ImageReader, Rgba, RgbaImage};
use plurimus::raster::{HalfblockGrid, PixelGrid, blit_halfblocks};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Offset, Rect};
use plurimus::ratatui_core::style::Color;

use self::uncovered::Shown;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::theme::Theme;
use crate::ui::reading::layout::{Page, PlacedUnit};
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;

/// Pixels of a picture as stored that one cell across stands for, which is
/// what its natural size on the page is reckoned at.
const PIXELS_PER_COLUMN: f64 = 8.0;

/// How many times as tall as it is wide a cell of the screen is: twice, until
/// the screen says.
#[derive(Debug, Clone, Copy, PartialEq, Resource)]
pub struct CellShape(f64);

impl Default for CellShape {
    fn default() -> Self {
        Self(2.0)
    }
}

impl CellShape {
    /// The shape of a cell `tall` times as tall as it is wide, if one can be.
    #[must_use]
    pub fn of(tall: f32) -> Option<Self> {
        (1.0..=4.0).contains(&tall).then(|| Self(f64::from(tall)))
    }

    /// The cells, across and down, that a picture of `width` by `height`
    /// pixels takes at its natural size.
    fn cells(self, (width, height): (u32, u32)) -> (f64, f64) {
        let across = f64::from(width) / PIXELS_PER_COLUMN;
        (across, f64::from(height) / (PIXELS_PER_COLUMN * self.0))
    }
}

/// The sizes the open chapter's pictures are laid out by, by `href`.
#[derive(Debug, Default, Resource)]
pub struct PictureSizes {
    /// Each picture's size as stored, in pixels. Nothing for a picture that
    /// will not be drawn, so it is not tried again every time the reading
    /// moves.
    sized: HashMap<String, Option<(u32, u32)>>,
}

impl PictureSizes {
    /// The cells, across and down, that the picture at `href` takes at its
    /// natural size on a screen of cells of this `shape`, if it is drawn.
    #[must_use]
    pub fn cells(&self, href: &str, shape: CellShape) -> Option<(f64, f64)> {
        self.get(href).map(|size| shape.cells(size))
    }

    /// The size the picture at `href` has as stored, in pixels, if it is
    /// drawn.
    fn get(&self, href: &str) -> Option<(u32, u32)> {
        self.sized.get(href).copied().flatten()
    }

    /// Whether these are exactly the pictures `named`.
    fn holds_only(&self, named: &[&str]) -> bool {
        named.len() == self.sized.len() && named.iter().all(|href| self.sized.contains_key(*href))
    }
}

/// The open chapter's pictures decoded, by `href`, each shrunk to
/// [`LONGEST_KEPT`] where it was larger.
#[derive(Debug, Default, Resource)]
pub struct Pictures {
    held: HashMap<String, Arc<RgbaImage>>,
}

impl Pictures {
    /// The pixels of the picture at `href`, once decoded.
    #[must_use]
    pub fn get(&self, href: &str) -> Option<&Arc<RgbaImage>> {
        self.held.get(href)
    }
}

/// A picture as a page draws it: in half-blocks, and in the pixels drawn over
/// those where it can be.
#[derive(Debug, Clone)]
pub struct DrawnPicture {
    /// The cells it covers.
    pub area: Rect,
    /// It in half-blocks, from the origin.
    cells: Arc<Buffer>,
    /// Its own pixels, on the theme's ground where they were clear.
    pub pixels: Arc<RgbaImage>,
}

/// The same picture over the same cells.
impl PartialEq for DrawnPicture {
    fn eq(&self, other: &Self) -> bool {
        self.area == other.area && Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}

impl DrawnPicture {
    /// Draws it in half-blocks over its cells of `buffer`.
    pub fn draw_in(&self, buffer: &mut Buffer) {
        for (position, cell) in self.area.positions().zip(&self.cells.content) {
            if let Some(under) = buffer.cell_mut(position) {
                under.clone_from(cell);
            }
        }
    }

    /// Whether every cell of `frame` it covers is its own.
    fn is_whole_in(&self, frame: &Buffer) -> bool {
        (self.area.positions().zip(&self.cells.content))
            .all(|(position, cell)| frame.cell(position) == Some(cell))
    }

    /// It over the same cells counted from `page`'s corner.
    #[must_use]
    pub fn on(mut self, page: Rect) -> Self {
        let corner = Offset::new(i32::from(page.x), i32::from(page.y));
        self.area = self.area.offset(corner);
        self
    }
}

/// Pictures in half-blocks, as they were drawn over the cells they have
/// covered, by `href` and size, so neither a redraw nor a page turned back to
/// scales them again.
type Scaled = HashMap<(Box<str>, u16, u16), Arc<Buffer>>;

/// What the page needs to draw its pictures.
#[derive(SystemParam)]
pub struct Picturing<'w, 's> {
    sizes: Res<'w, PictureSizes>,
    pictures: Res<'w, Pictures>,
    preferences: Res<'w, Preferences>,
    theme: Res<'w, Theme>,
    shown: ResMut<'w, Shown>,
    scaled: Local<'s, Scaled>,
    /// The pixels of each on the theme's ground, by `href`.
    grounded: Local<'s, HashMap<Box<str>, Arc<RgbaImage>>>,
}

impl Picturing<'_, '_> {
    /// Whether a picture arrived since the page was last drawn, which
    /// redraws it without laying it out again. Never in a window, which
    /// draws its pictures apart from the page.
    pub fn is_changed(&self) -> bool {
        self.pictures.is_changed() && !self.preferences.is_windowed()
    }

    /// Says that nothing with a picture on it is drawn.
    pub fn none(&mut self) {
        self.shown.0.clear();
    }

    /// The pictures `page` places, scaled to their cells, and kept as
    /// [`Shown`] over the screen's, the page being at `at`; none in a window,
    /// which draws each at its own pixels. What was scaled is let go of when
    /// the pictures named change, or the ground they are laid on: a picture
    /// arriving only adds one, so what was scaled before it still stands.
    pub fn drawn(&mut self, page: &Page, at: Rect) -> Vec<DrawnPicture> {
        if self.sizes.is_changed() || self.theme.is_changed() {
            self.scaled.clear();
            self.grounded.clear();
        }
        if self.preferences.is_windowed() {
            return Vec::new();
        }
        let ground = self.theme.ground.map(|ground| ground.bg);
        let mut drawn = Vec::new();
        for picture in page.units.iter().filter_map(PlacedUnit::picture) {
            let Some(held) = self.pictures.get(&picture.href) else {
                continue;
            };
            let area = picture.area;
            let pixels = (self.grounded.entry(picture.href.clone()))
                .or_insert_with(|| grounded(held, ground));
            let key = (picture.href.clone(), area.width, area.height);
            let cells =
                (self.scaled.entry(key)).or_insert_with(|| Arc::new(halfblocks(pixels, area)));
            drawn.push(DrawnPicture {
                area,
                cells: Arc::clone(cells),
                pixels: Arc::clone(pixels),
            });
        }
        self.shown.0 = drawn.iter().map(|picture| picture.clone().on(at)).collect();
        drawn
    }
}

/// `pixels` on `ground` wherever they are clear, which every cell of a
/// picture is then drawn in; as they are where none is, or the ground is the
/// terminal's own.
fn grounded(pixels: &Arc<RgbaImage>, ground: Option<Color>) -> Arc<RgbaImage> {
    let Some(Color::Rgb(red, green, blue)) = ground else {
        return Arc::clone(pixels);
    };
    if pixels.pixels().all(|pixel| pixel.0[3] == u8::MAX) {
        return Arc::clone(pixels);
    }
    let (width, height) = pixels.dimensions();
    let mut laid = RgbaImage::from_pixel(width, height, Rgba([red, green, blue, u8::MAX]));
    overlay(&mut laid, &**pixels, 0, 0);
    Arc::new(laid)
}

/// `pixels` in half-blocks over the cells of `area`, a pixel to each half of
/// one, averaged rather than sampled so a photograph shrunk to a few dozen
/// cells keeps its shapes.
fn halfblocks(pixels: &RgbaImage, area: Rect) -> Buffer {
    let (across, down) = (u32::from(area.width), u32::from(area.height) * 2);
    let small = resize(pixels, across, down, FilterType::Triangle);
    let small = PixelGrid::rgba8(small.as_raw(), across as usize, down as usize);
    let cells = Rect::new(0, 0, area.width, area.height);
    let mut grid = HalfblockGrid::new(cells);
    let fit = grid.subcell_area();
    blit_halfblocks(&mut grid, &small, fit);
    let mut buffer = Buffer::empty(cells);
    grid.resolve_into(&mut buffer);
    buffer
}

/// The size the picture `bytes` hold says it is, read from its header
/// alone, if it is in a format drawn here and covers a pixel.
fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// The pixels of the picture `bytes` hold, shrunk to [`LONGEST_KEPT`]
/// where it is larger, if it is in a format drawn here.
fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let kept = if decoded.width().max(decoded.height()) > LONGEST_KEPT {
        decoded.thumbnail(LONGEST_KEPT, LONGEST_KEPT)
    } else {
        decoded
    };
    Some(kept.into_rgba8())
}

/// A picture decoded on the thread: its `href`, and its pixels.
type Decoded = (String, RgbaImage);

/// The open chapter's pictures still being decoded, on a thread of their
/// own so that a chapter opens without waiting on them. The receiving half
/// is behind a lock, because a resource is shared between threads and a
/// channel's receiving half is not.
#[derive(Debug, Resource)]
pub struct Decoding {
    heard: Mutex<Receiver<Decoded>>,
}

impl Decoding {
    /// Starts a thread decoding `pictures`, each an `href` and its encoded
    /// bytes, in turn, and sending each one that decodes. It stops at the
    /// first it has no one left to hand to.
    fn start(pictures: Vec<(String, Vec<u8>)>) -> Self {
        let (says, heard) = wake::channel();
        let started = background::start("langdu-pictures", move || {
            for (href, bytes) in pictures {
                let Some(pixels) = decode(&bytes) else {
                    continue;
                };
                if says.send((href, pixels)).is_err() {
                    return;
                }
            }
        });
        // A thread that never started hangs up at once, which withdraws
        // every picture it was handed.
        if let Err(why) = started {
            tracing::warn!(%why, "no thread to decode the chapter's pictures");
        }
        Self {
            heard: Mutex::new(heard),
        }
    }
}

/// Holds the size of each picture the open chapter names and no others,
/// or none while pictures are turned off, and hands every one not yet
/// decoded to a thread. What is already held is not read again unless the
/// book or its chapter changed, since another book may keep other pixels
/// at the same `href`. A new set of pictures leaves the last thread no one
/// to hand its pictures to, so it stops.
pub fn hold_pictures(
    reading: Res<Reading>,
    opened: Res<Opened>,
    preferences: Res<Preferences>,
    (mut sizes, mut pictures): (ResMut<PictureSizes>, ResMut<Pictures>),
    mut commands: Commands,
) {
    if !reading.is_changed() && !opened.is_changed() && !preferences.is_changed() {
        return;
    }
    let named: Vec<&str> = if preferences.settings().pictures {
        named_by(&reading)
    } else {
        Vec::new()
    };
    let is_same_chapter = !opened.is_changed();
    if is_same_chapter && sizes.holds_only(&named) {
        return;
    }
    let mut was_sized = std::mem::take(&mut sizes.sized);
    let mut was_held = std::mem::take(&mut pictures.held);
    if !is_same_chapter {
        was_sized.clear();
        was_held.clear();
    }
    let images = &opened.book().images;
    let mut undecoded = Vec::new();
    for href in named {
        let bytes = || {
            (images.iter())
                .find(|image| image.href == href)
                .map(|image| image.bytes.as_slice())
        };
        let size = (was_sized.remove(href)).unwrap_or_else(|| bytes().and_then(size_of));
        sizes.sized.insert(href.to_owned(), size);
        if let Some(pixels) = was_held.remove(href) {
            pictures.held.insert(href.to_owned(), pixels);
        } else if let Some(bytes) = size.and_then(|_| bytes()) {
            undecoded.push((href.to_owned(), bytes.to_vec()));
        }
    }
    if undecoded.is_empty() {
        commands.remove_resource::<Decoding>();
    } else {
        commands.insert_resource(Decoding::start(undecoded));
    }
}

/// Keeps each picture decoded since the last frame that the open chapter
/// still names, which redraws the page without laying it out again. Once
/// the thread is done, a picture sized but never sent did not decode, and
/// its size is withdrawn, so the page is laid out without it.
pub fn take_pictures(
    decoding: Option<Res<Decoding>>,
    (mut sizes, mut pictures): (ResMut<PictureSizes>, ResMut<Pictures>),
    mut commands: Commands,
) {
    let Some(decoding) = decoding else {
        return;
    };
    // Only a panic on this thread poisons the lock, and a receiver holds
    // nothing a panic could leave half done.
    let heard = (decoding.heard.lock()).unwrap_or_else(PoisonError::into_inner);
    loop {
        match heard.try_recv() {
            Ok((href, pixels)) if sizes.get(&href).is_some() => {
                pictures.held.insert(href, Arc::new(pixels));
            }
            Ok(_) => (),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => break,
        }
    }
    // Read before anything is written, so a thread that sent everything
    // lays nothing out again.
    let lost: Vec<String> = (sizes.sized.iter())
        .filter(|(href, size)| size.is_some() && !pictures.held.contains_key(*href))
        .map(|(href, _)| href.clone())
        .collect();
    for href in lost {
        sizes.sized.insert(href, None);
    }
    commands.remove_resource::<Decoding>();
}

/// Every picture the reading's blocks name, each once.
fn named_by(reading: &Reading) -> Vec<&str> {
    let mut named: Vec<&str> = Vec::new();
    for block in reading.document().blocks() {
        if let BlockKind::Image { href, .. } = &block.kind
            && !named.contains(&href.as_str())
        {
            named.push(href);
        }
    }
    named
}

#[cfg(test)]
pub(crate) mod tests;
