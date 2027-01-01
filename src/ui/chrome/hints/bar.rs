//! The row along the bottom laid out for a finger: each hint a boxed
//! button three rows tall, those that never give way at its far right, and
//! what a click on any hint does, in either layout.

use crate::common::command::{find, other, reading, voice, words};
use crate::common::keys::{Held, Key};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, On, Query, Res, Resource};
use bevy_input::ButtonState;
use bevy_ui::{Node, Val};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::input::{KeyModifiers, TerminalInput};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_widgets::block::Block;
use plurimus::terminal::CellSize;
use plurimus::ui::pointer::pointer_cell;
use plurimus::widget::{TerminalWidget, UiWidget};
use rust_i18n::t;

use super::fit::give_way;
use super::{Hint, Press, Pressed};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::keys::{Holder, framework_key};
use crate::ui::chrome::layout::{HINT_ROWS, Slot};
use crate::ui::chrome::theme::Theme;
use crate::ui::settings::Preferences;
use crate::ui::text::display_width;

/// Rows the row takes laid out for a finger.
pub const TOUCH_ROWS: u16 = 3;

/// Cells a button's border and the space inside it take beside its label.
const BUTTON_PADDING: u16 = 4;

/// What the play button shows while the voice reads.
const PAUSE_GLYPH: &str = "⏸";

/// What the play button shows while it does not.
const PLAY_GLYPH: &str = "▶";

/// The line the play button runs.
const PLAYBACK: &str = voice::PLAYBACK_TOGGLE.name;

/// The lines a glyph is drawn beside, for the way each moves.
const SENTENCE_PREVIOUS: &str = reading::SENTENCE_PREVIOUS.name;
const SENTENCE_NEXT: &str = reading::SENTENCE_NEXT.name;
const CHAPTER_PREVIOUS: &str = reading::CHAPTER_PREVIOUS.name;
const CHAPTER_NEXT: &str = reading::CHAPTER_NEXT.name;
const PAGE_PREVIOUS: &str = reading::PAGE_PREVIOUS.name;
const PAGE_NEXT: &str = reading::PAGE_NEXT.name;
const WORD_SAVE: &str = words::WORD_SAVE.name;
const WORD_SPEAK: &str = words::WORD_SPEAK.name;

/// The command the arrows under Alt run in the reader.
const STRIDE: &str = reading::FOCUS_STRIDE.name;

/// What a finger is given in its place: a sentence on, and a sentence back.
const STRIDE_LINES: [&str; 2] = [SENTENCE_NEXT, SENTENCE_PREVIOUS];

/// What a line that moves up or down ends on, as `job-move up` does.
const UP: &str = " up";
const DOWN: &str = " down";

/// The glyphs drawn beside a button's word.
const BACK_GLYPH: &str = "◀";
const ON_GLYPH: &str = "▶";
const UP_GLYPH: &str = "▲";
const DOWN_GLYPH: &str = "▼";
const SAVE_GLYPH: &str = "☆";
const SPEAK_GLYPH: &str = "🔊";

/// Where a button's label starts inside it: past its border and a space.
const LABEL_INSET: u16 = 2;

/// The row of a button its label is drawn on, between its borders.
const LABEL_ROW: u16 = 1;

/// Cells kept between the buttons and those at the far right.
const GLOBALS_GAP: u16 = 1;

/// Where on the row each hint's keys were drawn, and what a click there
/// does, in screen cells.
#[derive(Resource, Debug, Default)]
pub struct HintTargets(pub Vec<(Rect, Press)>);

impl HintTargets {
    /// What a click on `cell` does, if it landed on a hint.
    fn at(&self, cell: Position) -> Option<Press> {
        self.0
            .iter()
            .find(|(rect, _)| rect.contains(cell))
            .map(|(_, press)| *press)
    }
}

/// One button: what it says, and what a click on it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// Its label: a glyph where its key has one, and the hint's word.
    pub label: String,
    /// What it runs.
    pub press: Press,
}

/// Every button `hints` make, most useful first: one per key, less the
/// keys that only move a cursor the finger moves itself.
#[must_use]
pub fn buttons(hints: &[Hint], is_sounding: bool) -> Vec<Button> {
    hints
        .iter()
        .flat_map(|hint| {
            if hint.presses().any(|(_, press)| is_stride(press)) {
                return line_buttons(&STRIDE_LINES);
            }
            hint.presses()
                .filter(|(pressed, _)| !is_cursor_key(*pressed))
                .map(|(_, press)| Button {
                    label: label_of(press, &hint.word, is_sounding),
                    press,
                })
                .collect()
        })
        .collect()
}

/// Whether `press` strides, which on screen has no one way to point: where
/// a stride goes turns with the text, so a finger is given the sentence.
fn is_stride(press: Press) -> bool {
    matches!(press, Press::Line(line) if line.starts_with(STRIDE))
}

/// A button for each of `lines`, under its own command's word. They run
/// their lines whatever key they are bound to, or none.
fn line_buttons(lines: &[&'static str]) -> Vec<Button> {
    lines
        .iter()
        .filter_map(|line| {
            let spec = find(line)?;
            let press = Press::Line(spec.name);
            Some(Button {
                label: label_of(press, &spec.hint(), false),
                press,
            })
        })
        .collect()
}

/// What follows the touch row's own buttons, where a key reaches it: the
/// button that lays out every other command, which never gives way.
const MORE: &str = "⋯";

/// Every button for `holder`, most useful first, the card's own first
/// while it stands; and apart, the button to every other command, which
/// the row ends on where a key reaches it.
#[must_use]
pub fn touch_buttons(
    hints: &[Hint],
    holder: Holder,
    is_popup_open: bool,
    is_sounding: bool,
) -> (Vec<Button>, Option<Button>) {
    let shown = buttons(hints, is_sounding);
    // The card's buttons are the reader's: an overlay over the card has its own.
    let shown = if is_popup_open && holder == Holder::Reader {
        with_card(shown)
    } else {
        shown
    };
    let more = (!matches!(holder, Holder::Sheet | Holder::Confirm)).then(|| Button {
        label: MORE.to_owned(),
        press: Press::Line(other::SHEET_OPEN.name),
    });
    (shown, more)
}

/// What the card offers a finger while it stands, ahead of everything
/// else: the dictionary either side, keeping the word, and hearing it.
const CARD_LINES: [&str; 4] = [
    words::DICTIONARY_PREVIOUS.name,
    words::DICTIONARY_NEXT.name,
    WORD_SAVE,
    WORD_SPEAK,
];

/// `shown` with the card's own buttons put first, while it stands.
fn with_card(mut shown: Vec<Button>) -> Vec<Button> {
    let mut card = line_buttons(&CARD_LINES);
    shown.retain(|button| !card.iter().any(|kept| kept.press == button.press));
    card.extend(shown);
    card
}

/// Whether `pressed` only moves a cursor: a bare arrow, or Tab.
fn is_cursor_key((key, held): Pressed) -> bool {
    held == Held::Bare && (key.is_arrow() || key == Key::Tab)
}

/// A button for each of the keys at the right, named by its word.
#[must_use]
pub fn global_buttons(globals: &[Hint]) -> Vec<Button> {
    globals
        .iter()
        .filter_map(|hint| {
            let (_, press) = hint.presses().next()?;
            Some(Button {
                label: hint.word.clone(),
                press,
            })
        })
        .collect()
}

/// What the button for `press` says: its glyph before or after `word`.
#[must_use]
pub fn label_of(press: Press, word: &str, is_sounding: bool) -> String {
    if press == Press::Line(PLAYBACK) {
        return if is_sounding {
            format!("{PAUSE_GLYPH} {}", t!("touch.pause"))
        } else {
            format!("{PLAY_GLYPH} {word}")
        };
    }
    match glyph_of(press) {
        Some((glyph, false)) => format!("{glyph} {word}"),
        Some((glyph, true)) => format!("{word} {glyph}"),
        None => word.to_owned(),
    }
}

/// The glyph a press is drawn with, and whether it follows the word: the
/// way it moves, where two buttons share a word and differ in direction.
fn glyph_of(press: Press) -> Option<(&'static str, bool)> {
    match press {
        Press::Line(SENTENCE_PREVIOUS | CHAPTER_PREVIOUS) => Some((BACK_GLYPH, false)),
        Press::Line(SENTENCE_NEXT | CHAPTER_NEXT) => Some((ON_GLYPH, true)),
        Press::Line(PAGE_PREVIOUS) | Press::Key(Key::PageUp) => Some((UP_GLYPH, false)),
        Press::Line(PAGE_NEXT) | Press::Key(Key::PageDown) => Some((DOWN_GLYPH, true)),
        Press::Line(WORD_SAVE) => Some((SAVE_GLYPH, false)),
        Press::Line(WORD_SPEAK) => Some((SPEAK_GLYPH, false)),
        Press::Line(line) if line.ends_with(UP) => Some((UP_GLYPH, false)),
        Press::Line(line) if line.ends_with(DOWN) => Some((DOWN_GLYPH, true)),
        Press::Line(_) | Press::Key(_) => None,
    }
}

/// The row laid out for a finger in `area`: as many buttons as fit
/// beside `globals` at the far right, most useful first, then `more`; and
/// where each was drawn. `more` never gives way, and `globals` only to the
/// first button.
#[must_use]
pub fn touch_row(
    buttons: Vec<Button>,
    more: Option<Button>,
    mut globals: Vec<Button>,
    area: Rect,
    theme: &Theme,
) -> (UiWidget, Vec<(Rect, Press)>) {
    let kept = GLOBALS_GAP + more.as_ref().map_or(0, width_of);
    let first = buttons.first().map_or(0, width_of);
    give_way(
        &mut globals,
        |button| Some(button.press),
        |globals| globals.iter().map(width_of).sum::<u16>() + kept + first <= area.width,
    );
    let right: u16 = globals.iter().map(width_of).sum();
    let room = area.width.saturating_sub(right + kept);
    let mut x = 0;
    let fitting = buttons.into_iter().take_while(|button| {
        x += width_of(button);
        x <= room
    });
    let mut drawn = Vec::new();
    let mut targets = Vec::new();
    let mut place = |left: u16, button: Button| {
        let width = width_of(&button);
        targets.push((
            Rect::new(area.x + left, area.y, width, TOUCH_ROWS),
            button.press,
        ));
        drawn.push((Rect::new(left, 0, width, TOUCH_ROWS), button.label));
        width
    };
    let mut left = 0;
    for button in fitting.chain(more) {
        left += place(left, button);
    }
    let mut left = area.width.saturating_sub(right);
    for button in globals {
        left += place(left, button);
    }
    let bar = TouchBar {
        buttons: drawn,
        border: theme.border,
    };
    (UiWidget::new(bar), targets)
}

/// How wide a button is drawn: its label, inside its border.
fn width_of(button: &Button) -> u16 {
    display_width(&button.label) + BUTTON_PADDING
}

#[derive(Debug)]
struct TouchBar {
    buttons: Vec<(Rect, String)>,
    border: Style,
}

impl TerminalWidget for TouchBar {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        for (rect, label) in &self.buttons {
            let placed =
                Rect::new(area.x + rect.x, area.y, rect.width, rect.height).intersection(area);
            Block::bordered()
                .border_style(self.border)
                .render(placed, buffer);
            let inside = Rect::new(
                placed.x + LABEL_INSET,
                placed.y + LABEL_ROW,
                placed.width.saturating_sub(LABEL_INSET),
                1,
            )
            .intersection(area);
            Line::raw(label.as_str()).render(inside, buffer);
        }
    }
}

/// Runs what a click on a hint asks for: a binding's line, or a widget's
/// own key pressed as the keyboard would.
pub fn press_hint(
    click: On<PointerClick>,
    (cell, targets, registry): (Res<CellSize>, Res<HintTargets>, Res<Registry>),
    mut input: TerminalInput,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    match targets.at(pointer_cell(&click.pointer, *cell)) {
        Some(Press::Line(line)) => registry.run_line(&mut commands, line),
        Some(Press::Key(key)) => {
            let key = framework_key(key);
            input.key(
                key.clone(),
                ButtonState::Pressed,
                false,
                KeyModifiers::default(),
            );
            input.key(key, ButtonState::Released, false, KeyModifiers::default());
        }
        None => {}
    }
}

/// Gives the row its rows: three for a finger, one otherwise.
pub fn size_hints(preferences: Res<Preferences>, mut slots: Query<(&Slot, &mut Node)>) {
    if !preferences.is_changed() {
        return;
    }
    let rows = if preferences.settings().touch {
        TOUCH_ROWS
    } else {
        HINT_ROWS
    };
    let height = Val::Rem(f32::from(rows));
    for (slot, mut node) in &mut slots {
        if *slot == Slot::Hints && node.height != height {
            node.height = height;
        }
    }
}

#[cfg(test)]
mod tests;
