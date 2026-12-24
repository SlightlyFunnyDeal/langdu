//! The dictionary popup: what a word means, shown beside the word.

use crate::common::command::{Args, Outcome, words};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, Res, ResMut, With, Without};
use bevy_ecs::system::{In, SystemParam};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::ratatui_core::layout::{Rect, Size};
use plurimus::ratatui_core::text::Line;
use plurimus::terminal::{CellSize, TerminalSize};
use plurimus::ui::pointer::pointer_cell;
use plurimus::ui::{ComputedWidgetArea, PressFocusDisabled};
use plurimus::widget::{UiArea, UiWidget};
use plurimus::widgets::{Popover, PopoverSide};

use crate::client::shelf::names;
use crate::reader::Found;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::layout::{BodyRect, Slot};
use crate::ui::chrome::overlay::PADDING;
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::reading::card::{Chosen, Head, SPEAK_MARK, body, heading, shown, stepped};
use crate::ui::reading::layout::Orientation;
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::page::Paged;
use crate::ui::reading::pointer::turn_on_wheel;
use crate::ui::reading::saved::Saved;
use crate::ui::settings::Preferences;
use crate::ui::text::display_width;
use crate::ui::voice::transport::Pausing;

/// The popup showing what the focused word means, and how far down its
/// definition has been scrolled.
#[derive(Component, Debug, Default)]
pub struct Popup {
    offset: usize,
    /// Where the switcher's parts stand on its foot.
    switch: Option<Parts>,
}

impl Popup {
    /// Scrolls the definition by a view, which is what a paging key means
    /// while one is open: either way it is asking for more of what is on
    /// screen. One line of what was read stays, to carry the eye.
    pub fn scroll(&mut self, body_rows: u16, forward: bool) {
        let step = visible_rows(body_rows)
            .saturating_sub(SCROLL_OVERLAP)
            .max(1);
        self.offset = if forward {
            self.offset.saturating_add(step)
        } else {
            self.offset.saturating_sub(step)
        };
    }
}

/// Widest the popup gets, before the screen has its say. Wide enough that a
/// definition reads as prose, narrow enough to leave the page around it.
const MAX_WIDTH: u16 = 44;

/// Cells of screen the popup leaves showing around itself.
const SCREEN_MARGIN: u16 = 4;

/// Lines a scroll moves by, one short of a full view so a line of what was
/// read stays on screen to carry the eye.
const SCROLL_OVERLAP: usize = 1;

/// The border it draws in, top and bottom or left and right.
const BORDER: u16 = 2;

/// The rows that stay as the text under them scrolls: the heading and the
/// rule.
const HEAD_ROWS: usize = 2;

/// Every row of the card that is not its text: the border, the head, and a
/// blank one that keeps the text off the bottom border.
const FRAME_ROWS: u16 = BORDER + HEAD_ROWS as u16 + PADDING;

/// How tall it is before it has been told what it says.
const EMPTY: u16 = 0;

/// Shows what the focused word means, or closes what is showing; while the
/// voice reads on, pauses instead and shows the word being spoken.
pub fn toggle_popup(
    _: In<Args>,
    mut commands: Commands,
    popups: Query<Entity, With<Popup>>,
    anchors: Query<(Entity, &Slot), Without<Popup>>,
    mut pausing: Pausing,
) -> Outcome {
    let open = popups.iter().next();
    if pausing.is_sounding() {
        pausing.pause();
    } else if let Some(open) = open {
        commands.entity(open).despawn();
    }
    if open.is_some() {
        return Outcome::Done;
    }
    if let Some(anchor) = page_of(&anchors) {
        spawn_popup(&mut commands, anchor);
    }
    Outcome::Done
}

/// The page, which the popup hangs from.
fn page_of(anchors: &Query<(Entity, &Slot), Without<Popup>>) -> Option<Entity> {
    anchors
        .iter()
        .find(|(_, slot)| matches!(slot, Slot::Page))
        .map(|(entity, _)| entity)
}

fn spawn_popup(commands: &mut Commands, anchor: Entity) {
    let mut popup = commands.spawn((
        Popup::default(),
        UiWidget::default(),
        UiArea::Fill,
        Popover::new(anchor, Size::new(MAX_WIDTH, EMPTY)).with_side(PopoverSide::Top),
        PressFocusDisabled,
    ));
    turn_on_wheel(&mut popup);
    popup.observe(close_on_cross);
    popup.observe(speak_on_click);
    popup.observe(switch_on_click);
}

/// What a tap on the page opens and closes the popup with.
#[derive(SystemParam)]
pub struct Looking<'w, 's> {
    commands: Commands<'w, 's>,
    popups: Query<'w, 's, Entity, With<Popup>>,
    anchors: Query<'w, 's, (Entity, &'static Slot), Without<Popup>>,
    pausing: Pausing<'w>,
}

impl Looking<'_, '_> {
    /// Whether the popup is open.
    pub fn is_open(&self) -> bool {
        !self.popups.is_empty()
    }

    /// Opens the popup on the focused word, holding the voice where it is
    /// rather than landing the focus on the word it was saying.
    pub fn open(&mut self) {
        if self.pausing.is_sounding() {
            self.pausing.hold();
        }
        if self.is_open() {
            return;
        }
        if let Some(anchor) = page_of(&self.anchors) {
            spawn_popup(&mut self.commands, anchor);
        }
    }

    /// Closes the popup, if it is open.
    pub fn close(&mut self) {
        for popup in &self.popups {
            self.commands.entity(popup).despawn();
        }
    }
}

/// What the popup's head ends on in touch mode, which a tap closes it by.
const CROSS: &str = " ✗ ";

/// The corner cell the head's cross is drawn just inside.
const CORNER: u16 = 1;

/// Closes the popup on a tap on the cross in its head.
fn close_on_cross(
    click: On<PointerClick>,
    (cell, preferences): (Res<CellSize>, Res<Preferences>),
    areas: Query<&ComputedWidgetArea>,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary || !preferences.settings().touch {
        return;
    }
    let Ok(area) = areas.get(click.entity) else {
        return;
    };
    let at = pointer_cell(&click.pointer, *cell);
    let cross = area.0.right().saturating_sub(CORNER + display_width(CROSS));
    if at.y == area.0.y && (cross..area.0.right()).contains(&at.x) {
        commands.entity(click.entity).despawn();
    }
}

/// The heading's row, under the card's top border.
const HEADING_ROW: u16 = 1;

/// The command a click on [`SPEAK_MARK`] runs.
const WORD_SPEAK: &str = words::WORD_SPEAK.name;

/// Says the word on a click on the 🔊 in the popup's head, in any mode:
/// unlike the cross, it is always drawn.
fn speak_on_click(
    click: On<PointerClick>,
    (cell, registry): (Res<CellSize>, Res<Registry>),
    popups: Query<&ComputedWidgetArea, With<Popup>>,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok(area) = popups.get(click.entity) else {
        return;
    };
    let at = pointer_cell(&click.pointer, *cell);
    // The heading ends in it, inside the border and the padding.
    let to = area.0.right().saturating_sub(CORNER + PADDING);
    let from = to.saturating_sub(display_width(SPEAK_MARK));
    if at.y == area.0.y + HEADING_ROW && (from..to).contains(&at.x) {
        registry.run_line(&mut commands, WORD_SPEAK);
    }
}

/// Closes the popup if one is open, which is what Esc means over the page.
pub fn close_popup(_: In<Args>, mut looking: Looking) -> Outcome {
    looking.close();
    Outcome::Done
}

/// What the popup is drawn from, beyond the word and the screen.
#[derive(SystemParam)]
pub struct Card<'w> {
    chosen: Res<'w, Chosen>,
    saved: Res<'w, Saved>,
    preferences: Res<'w, Preferences>,
    look: Look<'w>,
    size: Res<'w, TerminalSize>,
    body: Res<'w, BodyRect>,
}

impl Card<'_> {
    fn is_changed(&self) -> bool {
        self.chosen.is_changed()
            || self.saved.is_changed()
            || self.preferences.is_changed()
            || self.look.is_changed()
    }
}

/// Keeps the popup on the focused word, and saying what that word means.
pub fn show_popup(
    focused: Focused,
    screen: Paged,
    card: Card,
    mut popups: Query<(&mut UiWidget, &mut Popover, &mut Popup)>,
) {
    let Ok((mut widget, mut popover, mut popup)) = popups.single_mut() else {
        return;
    };
    let is_moved = focused.is_changed() || card.chosen.is_changed();
    if !is_moved
        && !screen.is_changed()
        && !popover.is_added()
        && !popup.is_changed()
        && !card.is_changed()
    {
        return;
    }
    let Some(word) = focused.word() else {
        return;
    };
    if is_moved {
        popup.offset = 0;
    }

    let width = width_for(*card.size);
    let found = focused.found(&names(&card.preferences.settings().dictionaries));
    let at = shown(&found, &card.chosen);
    let theme = card.look.theme();
    let inner = width.saturating_sub(BORDER + 2 * PADDING);
    let (fixed, lines) = drawn(&card, (&found, at), word, inner, &theme);
    let rows = visible_rows(card.body.0.height).min(lines.len());
    popup.offset = popup.offset.min(lines.len().saturating_sub(rows));

    popover.size = Size::new(width, rows as u16 + FRAME_ROWS);
    hang(&mut popover, &focused, &screen, &card);
    let visible = fixed
        .into_iter()
        .chain(lines.iter().skip(popup.offset).take(rows).cloned())
        .collect();
    *widget = UiWidget::new(Definition {
        switcher: foot(&mut popup, &found, at, &theme),
        has_cross: card.preferences.settings().touch,
        lines: visible,
        more: lines.len() - popup.offset - rows,
    });
}

/// What the rule under the heading is drawn with.
const RULE: &str = "─";

/// The card's rows `inner` cells wide for `word`: those that stay as its
/// body scrolls - the heading and the rule under it - and the body.
fn drawn(
    card: &Card,
    (found, at): (&[Found<'_>], usize),
    word: &str,
    inner: u16,
    theme: &Theme,
) -> ([Line<'static>; HEAD_ROWS], Vec<Line<'static>>) {
    let settings = card.preferences.settings();
    let head = Head {
        word,
        is_saved: card.saved.words().holds(word),
        is_toned: settings.tones,
        reading: settings.card_reading,
    };
    let fixed = [
        heading(&head, found, at, inner, theme),
        Line::styled(RULE.repeat(usize::from(inner)), theme.pane_rule),
    ];
    (fixed, body(found, at, (&head, inner), theme))
}

/// Switches the open card to the next dictionary that holds the word.
pub fn next_dictionary(_: In<Args>, switching: Switching) -> Outcome {
    switching.step(true)
}

/// Switches the open card to the dictionary before.
pub fn previous_dictionary(_: In<Args>, switching: Switching) -> Outcome {
    switching.step(false)
}

/// What switching the card's dictionary reaches.
#[derive(SystemParam)]
pub struct Switching<'w, 's> {
    focused: Focused<'w>,
    preferences: Res<'w, Preferences>,
    chosen: ResMut<'w, Chosen>,
    popups: Query<'w, 's, (), With<Popup>>,
}

impl Switching<'_, '_> {
    /// Steps the choice one way, which with the card closed is nothing.
    fn step(mut self, is_forward: bool) -> Outcome {
        if self.popups.is_empty() {
            return Outcome::Done;
        }
        let order = names(&self.preferences.settings().dictionaries);
        let found = self.focused.found(&order);
        if let Some(name) = stepped(&found, &self.chosen, is_forward) {
            self.chosen.0 = Some(name);
        }
        Outcome::Done
    }
}

/// Hangs the popover, already sized, from the whole of the focused glyph,
/// on the side [`anchored`] picks.
fn hang(popover: &mut Popover, focused: &Focused, screen: &Paged, card: &Card) {
    let Some(glyph) = focused
        .span()
        .and_then(|span| screen.glyph_of(focused.text(), span.start))
    else {
        return;
    };
    let drawn = glyph.offset(screen.drawn_at().as_position().into());
    popover.side = anchored(
        screen.orientation(),
        drawn,
        popover.size,
        card.size.rect(),
        card.body.0,
    );
    popover.cells = Some(glyph);
}

/// Which side of the cells `glyph` is drawn in a card of size `card` opens
/// on, over what has been read: above a line where there is room, else below
/// it; right of a column where there is room, else left, else as for a line.
///
/// Room above ends at the body, the row over it being the frame's head,
/// which plurimus, knowing only the screen, would open over. Room below runs
/// to the screen's edge, over the hints if it must. With room on neither side
/// it stays above.
const fn anchored(
    orientation: Orientation,
    glyph: Rect,
    card: Size,
    screen: Rect,
    body: Rect,
) -> PopoverSide {
    let is_vertical = matches!(orientation, Orientation::Vertical);
    let fits_above = glyph.y >= body.y.saturating_add(card.height);
    let fits_below = glyph.bottom().saturating_add(card.height) <= screen.height;
    if is_vertical && glyph.right().saturating_add(card.width) <= screen.width {
        PopoverSide::Right
    } else if is_vertical && glyph.x >= card.width {
        PopoverSide::Left
    } else if fits_above || !fits_below {
        PopoverSide::Top
    } else {
        PopoverSide::Bottom
    }
}

/// How wide the popup is: the screen's, less a margin, and no wider than a
/// definition wants to be.
const fn width_for(size: TerminalSize) -> u16 {
    let room = size.rect().width.saturating_sub(SCREEN_MARGIN);
    let width = if MAX_WIDTH < room { MAX_WIDTH } else { room };
    if width > BORDER { width } else { BORDER + 1 }
}

/// How many lines of definition fit on screen at once.
///
/// The page's own band of rows, which a sidebar narrows rather than
/// shortens, so its height is the whole of the question.
const fn visible_rows(body_rows: u16) -> usize {
    let rows = body_rows.saturating_sub(FRAME_ROWS) as usize;
    if rows == 0 { 1 } else { rows }
}

mod drawn;
mod list;
mod switch;

pub use list::{CardListRoot, choose_picked, show_card_list};

use drawn::Definition;
use switch::{Parts, foot, switch_on_click};

#[cfg(test)]
mod tests;
