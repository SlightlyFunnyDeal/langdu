//! Every widget in the window: rendered as the terminal renders it, into a
//! buffer of its own area, and said back as text placed on the cells it
//! took.
//!
//! What a widget says is a child beneath the widget node's own children,
//! so bevy's stacking keeps an overlay over the page as the terminal's
//! does. A widget with no node of its own says inside its nearest ancestor
//! that has one, which plurimus stacks it within too; one with a global z
//! of its own, or no such ancestor, says over the whole tree at that z.

use std::sync::Arc;

use bevy_app::{App, Last};
use bevy_asset::Handle;
use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{
    Commands, Component, Entity, Has, IntoScheduleConfigs, On, Query, Remove, Res, With,
};
use bevy_ecs::system::SystemParam;
use bevy_image::Image;
use bevy_math::Vec2;
use bevy_text::{TextColor, TextFont, TextLayout, TextSpan};
use bevy_ui::widget::{ImageNode, Text};
use bevy_ui::{
    BackgroundColor, BorderColor, BorderRadius, ComputedNode, GlobalZIndex, Node, Overflow,
    PositionType, UiGlobalTransform, UiRect, UiTransform, Val, Val2,
};
use bevy_window::RequestRedraw;
use plurimus::ratatui_core::buffer::{Buffer, Cell as BufferCell};
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::ratatui_core::style::Modifier;
use plurimus::ratatui_core::widgets::StatefulWidget;
use plurimus::render::{DefaultCamera, ResolvedViewport};
use plurimus::terminal::CellSize;
use plurimus::tui_scrollview::{ScrollView, ScrollViewState};
use plurimus::ui::scroll::{LiveWidget, ScrollArea, ScrollOffset};
use plurimus::widget::{Hidden, TerminalWidget, UiArea, UiWidget, resolve_area};

use super::faces::Faces;
use super::inks::{inked, window_color};
use super::pictures::{Pictured, picture_the_page};
use super::said::{Run, Said, Stroked, UNTOUCHED, said};
use super::strokes::{Paint, Stroke, Turn, strokes, underline};
use crate::ui::chrome::layout::default_viewport;
use crate::ui::chrome::theme::Theme;
use crate::ui::text::display_width;

pub fn plugin(app: &mut App) {
    // Last, after every system that sets a widget; what it spawns is laid
    // out on the frame its redraw asks for.
    app.add_systems(
        Last,
        (despawn_retired, picture_the_page, say_widgets).chain(),
    );
    app.add_observer(unsay);
}

/// A widget's container goes when the widget does: one said at the root,
/// for a widget with no node, would otherwise stay drawn.
fn unsay(removed: On<Remove<SaidUnder>>, said: Query<&SaidUnder>, mut commands: Commands) {
    if let Ok(under) = said.get(removed.entity) {
        commands.entity(under.0).try_despawn();
    }
}

/// The node a widget's cells are said under.
#[derive(Component, Debug)]
pub(super) struct SaidUnder(pub(super) Entity);

/// A layer whose replacement is not laid out yet: bevy lays out what is
/// spawned here only on the next frame, so the layer stays drawn until
/// then rather than leave its widget blank for a frame.
#[derive(Component, Debug)]
struct Retired;

/// The layers retired a frame ago, whose replacements are now laid out.
fn despawn_retired(retired: Query<Entity, With<Retired>>, mut commands: Commands) {
    for layer in &retired {
        commands.entity(layer).despawn();
    }
}

/// What a widget last rendered to, so a widget set again to the same cells
/// is not said, nor the window redrawn, again.
#[derive(Component, Debug)]
struct Rendered(Buffer);

#[derive(SystemParam)]
struct Saying<'w, 's> {
    theme: Res<'w, Theme>,
    faces: Res<'w, Faces>,
    cell_size: Res<'w, CellSize>,
    default_camera: Res<'w, DefaultCamera>,
    cameras: Query<'w, 's, &'static ResolvedViewport>,
    containers: Query<'w, 's, (), With<Node>>,
    said: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    laid: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
}

type Widget<'a> = (
    Entity,
    Ref<'a, UiWidget>,
    Ref<'a, UiArea>,
    Option<&'a SaidUnder>,
    Option<&'a GlobalZIndex>,
    Option<(&'a ScrollArea, Ref<'a, ScrollOffset>)>,
    Option<Ref<'a, Pictured>>,
    Option<&'a Rendered>,
    Has<LiveWidget>,
    Has<Hidden>,
);

fn say_widgets(
    mut commands: Commands,
    saying: Saying,
    widgets: Query<Widget>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Some(viewport) = default_viewport(*saying.default_camera, &saying.cameras) else {
        return;
    };
    let is_restyled =
        saying.theme.is_changed() || saying.faces.is_changed() || saying.cell_size.is_changed();
    let mut has_said = false;
    for (entity, widget, area, under, z, scrolled, pictured, kept, is_live, is_hidden) in &widgets {
        let is_scrolled = scrolled
            .as_ref()
            .is_some_and(|(_, offset)| offset.is_changed());
        let is_repictured = pictured.as_ref().is_some_and(DetectChanges::is_changed);
        let held = under
            .map(|under| under.0)
            .filter(|held| saying.containers.contains(*held));
        // A live widget's state is behind a lock its `UiWidget` shares, so
        // it is rendered again every frame, as plurimus draws it.
        let is_moved =
            is_live || widget.is_changed() || area.is_changed() || is_scrolled || is_repictured;
        if !(is_restyled || is_moved || held.is_none()) {
            continue;
        }
        let rect = resolve_area(*area, viewport);
        let buffer = if is_hidden || rect.is_empty() {
            Buffer::empty(Rect::ZERO)
        } else {
            let scrolled = scrolled.map(|(area, offset)| (*area, offset.0));
            rendered(&widget.content(), scrolled, rect)
        };
        let is_due_anyway = held.is_none() || is_restyled || is_repictured;
        if !is_due_anyway && kept.is_some_and(|kept| kept.0 == buffer) {
            continue;
        }
        has_said = true;
        let (container, host) = saying.container(&mut commands, entity, held, z);
        for layer in saying.said.get(container).into_iter().flatten() {
            commands.entity(*layer).insert(Retired);
        }
        if !buffer.area.is_empty() {
            let origin = rect_origin(rect, host, saying.cell_size.vec());
            commands.entity(container).insert(placed(origin, None));
            // Despawned with its parent, a node is not first searched for
            // among its siblings, of which a toned page has hundreds.
            let layer = (placed(Vec2::ZERO, None), ChildOf(container));
            let layer = commands.spawn(layer).id();
            let pictured = pictured
                .as_deref()
                .map_or(&[][..], |pictured| &pictured.0[..]);
            saying.say_into(&mut commands, layer, &buffer, pictured);
        }
        commands.entity(entity).insert(Rendered(buffer));
    }
    if has_said {
        redraw.write(RequestRedraw);
    }
}

type Laid<'a> = (&'a ComputedNode, &'a UiGlobalTransform);

impl Saying<'_, '_> {
    /// The node `widget` says into, `held` or spawned, and how the node it
    /// is placed within is laid out.
    fn container(
        &self,
        commands: &mut Commands,
        widget: Entity,
        held: Option<Entity>,
        z: Option<&GlobalZIndex>,
    ) -> (Entity, Option<Laid<'_>>) {
        let (container, host) = match held {
            Some(held) => (held, self.parents.get(held).ok().map(ChildOf::parent)),
            None => self.spawn_container(commands, widget, z),
        };
        (container, host.and_then(|host| self.laid.get(host).ok()))
    }

    /// The node `widget` says into, and the node that node is placed
    /// within: the widget's own, first among its children; else, for a
    /// widget with no global z of its own, the nearest laid-out ancestor's,
    /// after its children; else none, at the window's root.
    fn spawn_container(
        &self,
        commands: &mut Commands,
        widget: Entity,
        z: Option<&GlobalZIndex>,
    ) -> (Entity, Option<Entity>) {
        let (container, host) = if self.laid.contains(widget) {
            let container = commands.spawn(Node::default()).id();
            commands.entity(widget).insert_children(0, &[container]);
            (container, Some(widget))
        } else {
            let host = z.is_none().then(|| {
                (self.parents.iter_ancestors(widget)).find(|ancestor| self.laid.contains(*ancestor))
            });
            let host = host.flatten();
            let container = match host {
                Some(host) => commands.spawn((Node::default(), ChildOf(host))).id(),
                None => commands
                    .spawn((Node::default(), z.copied().unwrap_or_default()))
                    .id(),
            };
            (container, host)
        };
        commands.entity(widget).insert(SaidUnder(container));
        (container, host)
    }

    fn say_into(
        &self,
        commands: &mut Commands,
        layer: Entity,
        buffer: &Buffer,
        pictured: &[(Rect, Handle<Image>)],
    ) {
        let areas: Vec<Rect> = pictured.iter().map(|(area, _)| *area).collect();
        spawn_said(commands, layer, &said(buffer, &areas, &self.faces), self);
        spawn_pictures(commands, layer, pictured);
    }
}

/// Each picture of `pictured` over its cells, under `layer`.
fn spawn_pictures(commands: &mut Commands, layer: Entity, pictured: &[(Rect, Handle<Image>)]) {
    for (area, image) in pictured {
        let corner = Vec2::new(f32::from(area.x), f32::from(area.y));
        let size = Vec2::new(f32::from(area.width), f32::from(area.height));
        commands.spawn((
            ImageNode::new(image.clone()),
            placed(corner, Some(size)),
            ChildOf(layer),
        ));
    }
}

/// `content` rendered over `area`, into cells left [`UNTOUCHED`] where it
/// draws nothing; a scroll area's as plurimus does, the whole content at
/// its own size and the window at `offset` of it copied in.
fn rendered(
    content: &Arc<dyn TerminalWidget>,
    scrolled: Option<(ScrollArea, Position)>,
    area: Rect,
) -> Buffer {
    let mut buffer = Buffer::filled(area, BufferCell::new(UNTOUCHED));
    let Some((scroll, offset)) = scrolled else {
        content.render(area, &mut buffer);
        return buffer;
    };
    let mut view = ScrollView::new(scroll.content_size).scrollbars_visibility(scroll.scrollbars);
    content.render(view.area(), view.buf_mut());
    view.render(area, &mut buffer, &mut ScrollViewState::with_offset(offset));
    buffer
}

/// Where `rect`'s corner falls within the container's parent, in cells:
/// within that node's padding box, or the window for a container at the
/// root.
fn rect_origin(rect: Rect, laid: Option<Laid>, cell: Vec2) -> Vec2 {
    let corner = Vec2::new(f32::from(rect.x), f32::from(rect.y));
    let Some((computed, transform)) = laid else {
        return corner;
    };
    let inner = (transform.translation - computed.size / 2.0 + computed.border.min_inset)
        * computed.inverse_scale_factor();
    corner - inner / cell
}

fn spawn_said(commands: &mut Commands, layer: Entity, said: &Said, saying: &Saying) {
    let at = |x: u16, y: u16| Vec2::new(f32::from(x), f32::from(y));
    let theme_paper = saying
        .theme
        .ground
        .and_then(|ground| window_color(ground.bg));
    for paper in &said.papers {
        let Some(color) = inked(paper.style, &saying.theme).1.or(theme_paper) else {
            continue;
        };
        let size = Vec2::new(f32::from(paper.width), 1.0);
        commands.spawn((
            placed(at(paper.x, paper.y), Some(size)),
            BackgroundColor(color),
            ChildOf(layer),
        ));
    }
    spawn_runs(commands, layer, &said.runs, saying);
    for stroked in &said.stroked {
        spawn_strokes(
            commands,
            (layer, at(stroked.x, stroked.y)),
            stroked,
            &saying.theme,
            saying.cell_size.vec(),
        );
    }
}

/// The runs under `layer`, those of one row as spans of one text, blanks
/// filling the cells between them: bevy lays out a node for each text and
/// none for a span, and a toned page has a run or more a character.
fn spawn_runs(commands: &mut Commands, layer: Entity, runs: &[Run], saying: &Saying) {
    // The text the row's next run joins, its row, and the column it ends at.
    let mut line: Option<(Entity, u16, u16)> = None;
    for run in runs {
        let is_bold = run.style.add_modifier.contains(Modifier::BOLD);
        let ink = inked(run.style, &saying.theme).0;
        let corner = Vec2::new(f32::from(run.x), f32::from(run.y));
        let columns = display_width(&run.text);
        if run.style.add_modifier.contains(Modifier::UNDERLINED) {
            let Stroke { at, size, .. } = underline(columns, saying.cell_size.vec());
            commands.spawn((
                placed(corner + at, Some(size)),
                BackgroundColor(ink),
                ChildOf(layer),
            ));
        }
        let set = (
            TextFont {
                font: saying.faces.source(is_bold),
                ..TextFont::default()
            },
            TextColor(ink),
        );
        let joined = line.filter(|(_, row, end)| !run.is_alone && *row == run.y && *end <= run.x);
        let text = if let Some((text, _, end)) = joined {
            let blanks = " ".repeat(usize::from(run.x - end));
            commands.spawn((TextSpan(blanks + &run.text), set, ChildOf(text)));
            text
        } else {
            let mut text = commands.spawn((
                Text::new(run.text.clone()),
                set,
                TextLayout::no_wrap(),
                placed(corner, None),
                ChildOf(layer),
            ));
            if let Some(squeeze) = run.squeeze {
                text.insert(squeezed(squeeze));
            }
            text.id()
        };
        if !run.is_alone {
            line = Some((text, run.y, run.x + columns));
        }
    }
}

/// What draws a run `squeeze` times as wide as its face sets it, still
/// starting at its corner. The node scales about its centre, so it is
/// moved back by half what the squeeze takes off its own laid-out width.
fn squeezed(squeeze: f32) -> UiTransform {
    UiTransform {
        translation: Val2::percent(-50.0 * (1.0 - squeeze), 0.0),
        scale: Vec2::new(squeeze, 1.0),
        ..UiTransform::IDENTITY
    }
}

/// The rectangles `stroked` is drawn as, under `layer` at `corner`.
fn spawn_strokes(
    commands: &mut Commands,
    (layer, corner): (Entity, Vec2),
    stroked: &Stroked,
    theme: &Theme,
    cell: Vec2,
) {
    let (ink, paper) = inked(stroked.style, theme);
    for Stroke { at, size, paint } in strokes(&stroked.symbol, cell).unwrap_or_default() {
        let place = placed(corner + at, Some(size));
        let color = match paint {
            Paint::Ink => Some(ink),
            Paint::Ground => paper,
            Paint::Turn(turn) => {
                let overflow = Overflow::clip();
                let clip = (Node { overflow, ..place }, ChildOf(layer));
                let clip = commands.spawn(clip).id();
                commands.spawn((turning(turn, size), BorderColor::all(ink), ChildOf(clip)));
                continue;
            }
        };
        if let Some(color) = color {
            commands.spawn((place, BackgroundColor(color), ChildOf(layer)));
        }
    }
}

/// The node whose border is drawn as `turn`, in a stroke `size` cells big
/// that clips it to the one corner.
///
/// Twice the stroke each way, since a radius is held to half its node's
/// shorter side and the turn takes all of the stroke's. The border is a
/// share of the stroke's width, since one given as a length is rounded
/// down to a whole pixel where a straight line is rounded to the nearest,
/// and the two would meet at different weights.
fn turning(turn: Turn, size: Vec2) -> Node {
    let from = |is_near| {
        if is_near {
            Val::ZERO
        } else {
            Val::Percent(-100.0)
        }
    };
    Node {
        position_type: PositionType::Absolute,
        left: from(turn.is_left),
        top: from(turn.is_top),
        width: Val::Percent(200.0),
        height: Val::Percent(200.0),
        border: UiRect::all(Val::Percent(100.0 * turn.weight)),
        border_radius: BorderRadius::all(Val::Em(size.x)),
        ..Node::default()
    }
}

/// A node at `corner` within its container, `size` big or as its content,
/// both in cells.
fn placed(corner: Vec2, size: Option<Vec2>) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Em(corner.x),
        top: Val::Rem(corner.y),
        width: size.map_or(Val::Auto, |size| Val::Em(size.x)),
        height: size.map_or(Val::Auto, |size| Val::Rem(size.y)),
        ..Node::default()
    }
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec2;
    use bevy_ui::Val2;

    use super::squeezed;

    /// A glyph drawn at half its width from its own cell's edge: the node
    /// scales about its centre, so it moves back a quarter of its width.
    #[test]
    fn a_squeezed_run_keeps_to_its_corner() {
        let transform = squeezed(0.5);

        assert_eq!(transform.scale, Vec2::new(0.5, 1.0));
        assert_eq!(transform.translation, Val2::percent(-25.0, 0.0));
    }
}
