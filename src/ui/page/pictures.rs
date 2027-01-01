//! A page's pictures in the browser's own pixels, over the half-blocks the
//! canvas has them in.

use bevy_app::App;
use bevy_ecs::prelude::{Local, Res};
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{TerminalRenderAppExt, TerminalRenderSystems};
use wasm_bindgen::prelude::wasm_bindgen;

use crate::ui::reading::pictures::DrawnPicture;
use crate::ui::reading::pictures::uncovered::{Uncovered, add_uncovered};

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Takes every picture laid over the canvas away.
    #[wasm_bindgen(js_name = clearPictures)]
    fn clear_pictures();
    /// Lays a picture over the canvas: `place` is its column, its row, its
    /// width and its height in cells, and `pixels` the RGBA of its rows, each
    /// `across` pixels.
    #[wasm_bindgen(js_name = layPicture)]
    fn lay_picture(place: &[u16], across: u32, pixels: &[u8]);
}

/// Lays the page's pictures over the canvas, as long as each is whole on it.
pub fn add_pictures(app: &mut App) {
    add_uncovered(app);
    app.add_terminal_systems(TerminalRenderSystems::Cleanup, lay_over);
}

fn lay_over(uncovered: Res<Uncovered>, mut laid: Local<Vec<DrawnPicture>>) {
    if *laid == uncovered.whole() {
        return;
    }
    clear_pictures();
    for DrawnPicture { area, pixels, .. } in uncovered.whole() {
        let Rect {
            x,
            y,
            width,
            height,
        } = *area;
        lay_picture(&[x, y, width, height], pixels.width(), pixels.as_raw());
    }
    *laid = uncovered.whole().to_vec();
}
