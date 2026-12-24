//! The open chapter's pictures: each one's size, read from its header for
//! the page to lay out, and its pixels, decoded once on a thread of their
//! own for the page to draw when they arrive.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

use crate::client::device::outlived_here;
use crate::client::wake;
use crate::reader::BlockKind;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Local, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use image::imageops::{FilterType, resize};
use image::{ImageReader, RgbaImage};
use plurimus::ratatui_core::layout::Rect;

use crate::ui::book::opened::Opened;
use crate::ui::reading::layout::{Page, PlacedUnit};
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;

/// The longest side a picture is kept at once decoded: far more than any
/// page draws it at, and a bound on what a camera's photograph costs.
const LONGEST_KEPT: u32 = 1024;

/// The sizes the open chapter's pictures are laid out by, by `href`.
#[derive(Debug, Default, Resource)]
pub struct PictureSizes {
    /// Each picture's size as stored, in pixels. Nothing for a picture that
    /// will not be drawn, so it is not tried again every time the reading
    /// moves.
    sized: HashMap<String, Option<(u32, u32)>>,
}

impl PictureSizes {
    /// The size the picture at `href` is laid out by, if it is drawn.
    #[must_use]
    pub fn get(&self, href: &str) -> Option<(u32, u32)> {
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
    held: HashMap<String, RgbaImage>,
}

impl Pictures {
    /// The pixels of the picture at `href`, once decoded.
    #[must_use]
    pub fn get(&self, href: &str) -> Option<&RgbaImage> {
        self.held.get(href)
    }
}

/// A picture scaled to the cells it covers on a page, a pixel to each half
/// of a cell.
#[derive(Debug, Clone)]
pub struct DrawnPicture {
    /// The cells, at the page's own origin.
    pub area: Rect,
    /// `area.width` pixels across and twice `area.height` down.
    pub pixels: Arc<RgbaImage>,
}

/// Pictures scaled to the cells they have covered, by `href` and size, so
/// neither a redraw nor a page turned back to scales them again.
type Scaled = HashMap<(Box<str>, u16, u16), Arc<RgbaImage>>;

/// What the page needs to draw its pictures.
#[derive(SystemParam)]
pub struct Picturing<'w, 's> {
    sizes: Res<'w, PictureSizes>,
    pictures: Res<'w, Pictures>,
    preferences: Res<'w, Preferences>,
    scaled: Local<'s, Scaled>,
}

impl Picturing<'_, '_> {
    /// Whether a picture arrived since the page was last drawn, which
    /// redraws it without laying it out again. Never in a window, which
    /// draws its pictures apart from the page.
    pub fn is_changed(&self) -> bool {
        self.pictures.is_changed() && !self.preferences.is_windowed()
    }

    /// The pictures `page` places, scaled to their cells; none in a window,
    /// which draws each at its own pixels. What was scaled is let go of
    /// when the pictures named change: a picture arriving only adds one,
    /// so what was scaled before it still stands.
    pub fn drawn(&mut self, page: &Page) -> Vec<DrawnPicture> {
        if self.sizes.is_changed() {
            self.scaled.clear();
        }
        if self.preferences.is_windowed() {
            return Vec::new();
        }
        let mut drawn = Vec::new();
        for picture in page.units.iter().filter_map(PlacedUnit::picture) {
            let Some(held) = self.pictures.get(&picture.href) else {
                continue;
            };
            let area = picture.area;
            let key = (picture.href.clone(), area.width, area.height);
            let pixels = self
                .scaled
                .entry(key)
                .or_insert_with(|| Arc::new(scaled(held, area)));
            drawn.push(DrawnPicture {
                area,
                pixels: Arc::clone(pixels),
            });
        }
        drawn
    }
}

/// `pixels` scaled to `area`, averaged rather than sampled so a photograph
/// shrunk to a few dozen cells keeps its shapes.
fn scaled(pixels: &RgbaImage, area: Rect) -> RgbaImage {
    let across = u32::from(area.width);
    let down = u32::from(area.height) * 2;
    resize(pixels, across, down, FilterType::Triangle)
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
        let spawned = std::thread::Builder::new()
            .name("langdu-pictures".to_owned())
            .spawn(move || {
                outlived_here();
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
        if let Err(why) = spawned {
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
                pictures.held.insert(href, pixels);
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
