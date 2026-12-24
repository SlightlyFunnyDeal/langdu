//! Where the layout put each node, in whole cells: read from bevy's own
//! computed boxes at [`CellSize`] pixels a cell, so it reads the same in
//! the terminal, at a pixel a cell, as in a window.

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy_ecs::prelude::{Query, Res, ResMut, Resource, With};
use bevy_ui::{ComputedNode, UiGlobalTransform};
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{DefaultCamera, ResolvedViewport};
use plurimus::terminal::CellSize;
use plurimus::ui::node::node_cell_rects;
use plurimus::widget::{UiArea, local_area};

use super::Body;

/// The body's box in screen cells: what the page and its boxes are laid
/// out in.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Resource)]
pub struct BodyRect(pub Rect);

/// The default camera's viewport, in screen cells.
pub fn default_viewport(camera: DefaultCamera, cameras: &Query<&ResolvedViewport>) -> Option<Rect> {
    cameras.get(camera.0?).ok().map(|resolved| resolved.0)
}

/// Draws each widget where its node was laid out, every one again when
/// the cell changes. Layout speaks in screen cells and `UiArea::Fixed` in
/// camera-local ones.
pub fn place_widgets(
    default_camera: Res<DefaultCamera>,
    cameras: Query<&ResolvedViewport>,
    cell_size: Res<CellSize>,
    mut widgets: Query<(Ref<ComputedNode>, Ref<UiGlobalTransform>, &mut UiArea)>,
) {
    let Some(viewport) = default_viewport(*default_camera, &cameras) else {
        return;
    };
    for (computed, transform, mut area) in &mut widgets {
        if computed.is_changed() || transform.is_changed() || cell_size.is_changed() {
            let rect = node_cells(&computed, &transform, viewport, *cell_size);
            area.set_if_neq(UiArea::Fixed(local_area(rect, viewport)));
        }
    }
}

/// Keeps [`BodyRect`] on the body's laid-out box.
pub fn measure_body(
    default_camera: Res<DefaultCamera>,
    cameras: Query<&ResolvedViewport>,
    cell_size: Res<CellSize>,
    bodies: Query<(&ComputedNode, &UiGlobalTransform), With<Body>>,
    mut body: ResMut<BodyRect>,
) {
    let (Some(viewport), Ok((computed, transform))) =
        (default_viewport(*default_camera, &cameras), bodies.single())
    else {
        return;
    };
    body.set_if_neq(BodyRect(node_cells(
        computed, transform, viewport, *cell_size,
    )));
}

/// A node's box in screen cells, nothing where none of it is in view.
/// The default camera is the whole screen, so the viewport's origin, which
/// plurimus adds, is the screen's.
fn node_cells(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    viewport: Rect,
    cell_size: CellSize,
) -> Rect {
    let cell = cell_size.vec() / computed.inverse_scale_factor();
    node_cell_rects(computed, transform, None, viewport, cell).map_or(Rect::ZERO, |node| node.rect)
}
