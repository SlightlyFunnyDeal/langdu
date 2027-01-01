//! A page's pictures in the window: each an image over the cells the page
//! placed it on, in its own pixels rather than the terminal's half-blocks.

use std::collections::HashMap;

use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, Entity, Local, Query, Res, ResMut};
use bevy_ecs::system::SystemParam;
use bevy_image::Image;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use image::RgbaImage;
use plurimus::ratatui_core::layout::Rect;
use plurimus::terminal::CellSize;

use crate::ui::chrome::layout::Slot;
use crate::ui::reading::layout::PlacedUnit;
use crate::ui::reading::page::Paged;
use crate::ui::reading::pictures::{CellShape, PictureSizes, Pictures};

/// The pictures a widget shows, each over its cells from the widget's
/// corner.
#[derive(Component, Debug, Default, Clone, PartialEq)]
pub struct Pictured(pub Vec<(Rect, Handle<Image>)>);

/// The images made of the pictures held, by `href`, so turning a page back
/// does not upload a picture again.
#[derive(SystemParam)]
pub struct Uploads<'w, 's> {
    images: ResMut<'w, Assets<Image>>,
    made: Local<'s, HashMap<Box<str>, Handle<Image>>>,
}

impl Uploads<'_, '_> {
    /// The image of `pixels`, kept at `href`, made the first time it is
    /// asked for.
    fn image(&mut self, href: &str, pixels: &RgbaImage) -> Handle<Image> {
        let images = &mut self.images;
        (self.made.entry(href.into()))
            .or_insert_with(|| images.add(image_of(pixels)))
            .clone()
    }
}

/// Keeps the page widget's [`Pictured`] on the pictures its page places,
/// letting go of every image once the pictures named change. A picture
/// arriving only adds one, so what was uploaded before it still stands.
pub fn picture_the_page(
    screen: Paged,
    (sizes, pictures): (Res<PictureSizes>, Res<Pictures>),
    mut uploads: Uploads,
    pages: Query<(Entity, &Slot, Option<&Pictured>)>,
    mut commands: Commands,
) {
    if sizes.is_changed() {
        uploads.made.clear();
    } else if !screen.is_changed() && !pictures.is_changed() {
        return;
    }
    let placed = screen.page().map_or_else(Vec::new, |page| {
        let placed = page.units.iter().filter_map(PlacedUnit::picture);
        placed
            .filter_map(|picture| {
                let held = pictures.get(&picture.href)?;
                Some((picture.area, uploads.image(&picture.href, held)))
            })
            .collect()
    });
    let shown = Pictured(placed);
    for (page, slot, was) in &pages {
        if *slot == Slot::Page && was != Some(&shown) {
            commands.entity(page).insert(shown.clone());
        }
    }
}

/// Lays pictures out by the window's cells, which are taller than a
/// terminal's most often are.
pub fn fit_pictures(cell: Res<CellSize>, mut shape: ResMut<CellShape>) {
    if let Some(is) = CellShape::of(cell.y / cell.x) {
        shape.set_if_neq(is);
    }
}

/// `pixels` as an image the window can draw.
fn image_of(pixels: &RgbaImage) -> Image {
    let (width, height) = pixels.dimensions();
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels.as_raw().clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}
