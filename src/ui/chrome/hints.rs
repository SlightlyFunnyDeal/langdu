//! The row along the bottom: the keys of whatever holds the keyboard at
//! the left, and at the right the key closing the overlay in front and those
//! to what every view reaches - the settings, the commands and the help -
//! where a key reaches them.
//!
//! The keys are the binding table's, ranked by it, with the few a widget
//! answers for itself beside them. What fits is the most useful of them:
//! the hints give way first, the keys at the right only where they alone
//! do not fit.

use crate::common::command::{CommandContext, CommandSpec, other, reading};
use crate::common::keys::{Binding, Held, Key, spelled, spelled_bare};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Local, Query, Ref, Res, ResMut, With};
use bevy_ecs::system::SystemParam;
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::widget::{TerminalWidget, UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::keys::{Holder, Keyboard, Keys};
use crate::ui::chrome::layout::{Slot, draw_in, fixed, placement};
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::reading::layout::Orientation;
use crate::ui::reading::navigate::direction_in;
use crate::ui::reading::page::Flow;
use crate::ui::reading::parts::onward;
use crate::ui::reading::popup::Popup;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::text::display_width;
use crate::ui::voice::transport::Transport;

pub mod bar;

use bar::{HintTargets, global_buttons, touch_buttons, touch_row};

/// Cells between two hints.
const HINT_GAP: &str = "  ";

/// The cell kept clear at either end of the row.
const EDGE: &str = " ";

/// What is named at the row's right, in this order, where a key reaches
/// it, and never ranked among the rest: closing the overlay in front, and
/// what every view reaches.
const GLOBALS: [&str; 4] = [
    other::OVERLAY_CLOSE.name,
    other::SETTINGS_OPEN.name,
    other::PALETTE_OPEN.name,
    other::HELP_OPEN.name,
];

/// A key, and what is held with it.
pub type Pressed = (Key, Held);

/// What a click on one of a hint's keys does: run the line its binding
/// writes, or press a key a widget answers for itself, which has no line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// The line a binding writes.
    Line(&'static str),
    /// A bare key, pressed as the keyboard would.
    Key(Key),
}

/// One hint: the keys, and the word for what they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    keys: Vec<(Pressed, Press)>,
    /// What pressing one does.
    pub word: String,
    rank: u8,
    spelled: String,
    spans: Vec<(u16, u16)>,
    width: u16,
}

impl Hint {
    /// Keys a widget answers for itself, each pressed as itself.
    fn new(rank: u8, keys: &[Pressed], word: impl Into<String>) -> Self {
        let keys = keys.iter().map(|pressed| (*pressed, Press::Key(pressed.0)));
        Self::spelled_out(rank, keys.collect(), word.into())
    }

    /// A binding's key, which runs the line it writes.
    fn bound(rank: u8, pressed: Pressed, line: &'static str, word: impl Into<String>) -> Self {
        Self::spelled_out(rank, vec![(pressed, Press::Line(line))], word.into())
    }

    fn spelled_out(rank: u8, keys: Vec<(Pressed, Press)>, word: String) -> Self {
        let mut hint = Self {
            keys,
            word,
            rank,
            spelled: String::new(),
            spans: Vec::new(),
            width: 0,
        };
        hint.spell();
        hint
    }

    /// Adds a binding's key of the same rank to the ones named.
    fn press_too(&mut self, pressed: Pressed, line: &'static str) {
        self.keys.push((pressed, Press::Line(line)));
        self.spell();
    }

    /// Whether a binding's key is among those named, so another binding of
    /// its rank joins it rather than a widget's hint.
    fn is_bound(&self) -> bool {
        (self.keys.iter()).any(|(_, press)| matches!(press, Press::Line(_)))
    }

    /// Each key, with what a click on it does.
    pub fn presses(&self) -> impl Iterator<Item = (Pressed, Press)> + '_ {
        self.keys.iter().copied()
    }

    /// Spells the keys run together: arrows side by side, anything else
    /// between slashes, and a run held under one modifier written under
    /// one `Ctrl+` or `Shift+`.
    fn spell(&mut self) {
        let first = self.keys.first().map_or(Held::Bare, |((_, held), _)| *held);
        let shared = self.keys.iter().all(|((_, held), _)| *held == first);
        let separator = if self.keys.iter().all(|((key, _), _)| key.is_arrow()) {
            ""
        } else {
            "/"
        };
        let spellings: Vec<String> = self
            .keys
            .iter()
            .map(|((key, held), _)| {
                if shared {
                    spelled_bare(key, *held)
                } else {
                    spelled(key, *held)
                }
            })
            .collect();
        let prefix = if shared { first.prefix() } else { "" };
        self.spans = spans_of(&spellings, display_width(prefix), display_width(separator));
        self.spelled = format!("{prefix}{}", spellings.join(separator));
        self.width = display_width(&self.spelled) + display_width(EDGE) + display_width(&self.word);
    }

    /// The keys, as the row names them.
    #[must_use]
    pub fn keys(&self) -> &str {
        &self.spelled
    }

    const fn width(&self) -> u16 {
        self.width
    }
}

/// The cells each spelling takes in the run they are written in, the
/// prefix written under them all counted as the first one's.
fn spans_of(spellings: &[String], prefix: u16, separator: u16) -> Vec<(u16, u16)> {
    let mut start = 0;
    let mut end = prefix;
    spellings
        .iter()
        .map(|spelling| {
            end += display_width(spelling);
            let span = (start, end);
            end += separator;
            start = end;
            span
        })
        .collect()
}

/// The keys a list's cursor moves on, and Enter, as a widget answers them.
const VERTICAL: [Pressed; 2] = [(Key::ArrowUp, Held::Bare), (Key::ArrowDown, Held::Bare)];
const ENTER: [Pressed; 1] = [(Key::Enter, Held::Bare)];

/// The keys the open definition answers for itself: its scrolling, and
/// Enter putting it away.
fn popup_hints() -> Vec<Hint> {
    vec![
        Hint::new(
            0,
            &[(Key::PageDown, Held::Bare), (Key::PageUp, Held::Bare)],
            t!("hint.scroll"),
        ),
        Hint::new(0, &ENTER, t!("hint.close")),
    ]
}

/// The keys a widget answers for itself, which the binding table does not
/// hold: a list box's cursor, a field's Enter, a button's Enter. And the
/// open card's, which stand in for the page's only while it is open.
fn widget_hints(holder: Holder, is_popup_open: bool) -> Vec<Hint> {
    match holder {
        Holder::Reader if is_popup_open => popup_hints(),
        Holder::Choosing | Holder::Recent => vec![Hint::new(0, &ENTER, t!("hint.open.open"))],
        Holder::Palette => vec![Hint::new(0, &ENTER, t!("hint.palette.run"))],
        Holder::Contents => vec![
            Hint::new(0, &VERTICAL, t!("hint.move")),
            Hint::new(0, &ENTER, t!("hint.contents.go")),
        ],
        Holder::Jobs => vec![
            Hint::new(
                0,
                &[(Key::Character(" "), Held::Bare)],
                t!("hint.jobs.check"),
            ),
            Hint::new(0, &VERTICAL, t!("hint.select")),
        ],
        Holder::DictionaryImport => vec![
            Hint::new(0, &ENTER, t!("hint.dictionary-import.import")),
            Hint::new(
                0,
                &[(Key::Tab, Held::Bare)],
                t!("hint.dictionary-import.next"),
            ),
        ],
        Holder::NewsAdd => vec![Hint::new(0, &ENTER, t!("hint.news-add.add"))],
        Holder::Reader
        | Holder::Import
        | Holder::Help
        | Holder::Messages
        | Holder::Settings
        | Holder::Dictionaries
        | Holder::Words
        | Holder::Sheet
        | Holder::News
        | Holder::Sources
        | Holder::CardList
        | Holder::Links
        | Holder::Voices
        | Holder::About
        | Holder::Find => Vec::new(),
        Holder::Confirm => vec![Hint::new(0, &ENTER, t!("hint.confirm.choose"))],
    }
}

/// What decides which keys are hinted: what holds the keyboard, whether
/// the popup is open over it, and what the reader can run.
#[derive(SystemParam)]
pub struct Holding<'w, 's> {
    keyboard: Keyboard<'w, 's>,
    popups: Query<'w, 's, (), With<Popup>>,
    available: Res<'w, Available>,
    keys: Res<'w, Keys>,
    flow: Res<'w, Flow>,
}

impl Holding<'_, '_> {
    fn is_popup_open(&self) -> bool {
        !self.popups.is_empty()
    }
}

/// Whether `binding` does anything on `screen` in text run this way: a page
/// translates nothing, though a book may bring its English, and an arrow
/// across the lines steps through no word's parts.
fn is_live(binding: &Binding, screen: Screen, orientation: Orientation) -> bool {
    if screen == Screen::Page && binding.line == reading::TRANSLATION_TOGGLE.name {
        return false;
    }
    binding.command().is_none_or(|(command, args)| {
        command.name != reading::FOCUS_PART.name
            || direction_in(&args).is_ok_and(|direction| onward(direction, orientation).is_some())
    })
}

/// Every hint for `holder`, most useful first, and the keys the row ends
/// on: closing the overlay, the settings, the commands and the help, each
/// where a key reaches it - not a key a box would type - and the commands'
/// not while they are open.
///
/// Bindings sharing a rank are one hint, a widget's own never joined by
/// one; a key a widget answers for itself is that widget's, so a binding on
/// the same key is left out, and so is one whose command the reader cannot
/// run.
#[must_use]
pub fn hints_for(
    holder: Holder,
    is_popup_open: bool,
    available: &CommandContext,
    bindings: &[Binding],
) -> (Vec<Hint>, Vec<Hint>) {
    let mut hints = widget_hints(holder, is_popup_open);
    let claimed: Vec<Pressed> = hints
        .iter()
        .flat_map(|hint| hint.keys.iter().map(|(pressed, _)| *pressed))
        .collect();
    let reaching: Vec<(&Binding, &CommandSpec)> = bindings
        .iter()
        .filter(|binding| binding.when.allows(holder))
        .filter_map(|binding| Some((binding, binding.command()?.0)))
        .filter(|(_, command)| available.unmet(command.requires).is_none())
        .collect();
    for (binding, command) in &reaching {
        let pressed = (binding.key, binding.held);
        let Some(rank) = binding.hint.filter(|_| !claimed.contains(&pressed)) else {
            continue;
        };
        match hints
            .iter_mut()
            .find(|hint| hint.rank == rank && hint.is_bound())
        {
            Some(hint) => hint.press_too(pressed, binding.line),
            None => hints.push(Hint::bound(rank, pressed, binding.line, command.hint())),
        }
    }
    hints.sort_by_key(|hint| hint.rank);
    let is_open = |line: &str| holder == Holder::Palette && line == other::PALETTE_OPEN.name;
    let globals = GLOBALS
        .iter()
        .filter(|line| !is_open(line))
        .filter_map(|line| reaching.iter().find(|(binding, _)| binding.line == *line))
        .map(|(binding, command)| {
            Hint::bound(0, (binding.key, binding.held), binding.line, command.hint())
        })
        .collect();
    (hints, globals)
}

/// What the row says, cut to `width`: as many hints as fit, most useful
/// first, beside the keys at the right.
#[derive(Debug, PartialEq, Eq)]
pub struct Fitted {
    /// The hints that fit, in order.
    pub hints: Vec<Hint>,
    /// The keys at the right, kept unless they alone do not fit.
    pub globals: Vec<Hint>,
}

/// Fits the row into `width` cells.
#[must_use]
pub fn fitted((mut hints, mut globals): (Vec<Hint>, Vec<Hint>), width: u16) -> Fitted {
    let room = width.saturating_sub(display_width(EDGE) * 2);
    if run_width(&globals) > room {
        globals.clear();
    }
    let taken = match globals.as_slice() {
        [] => 0,
        globals => run_width(globals) + display_width(HINT_GAP),
    };
    let left = room.saturating_sub(taken);
    while !hints.is_empty() && run_width(&hints) > left {
        hints.pop();
    }
    Fitted { hints, globals }
}

/// What a run of hints takes, with the gaps between them.
fn run_width(hints: &[Hint]) -> u16 {
    let gaps = u16::try_from(hints.len().saturating_sub(1)).unwrap_or(u16::MAX);
    hints.iter().map(Hint::width).sum::<u16>() + gaps * display_width(HINT_GAP)
}

/// The hints last worked out, and whether the popup was open for them:
/// the play button's label moves far more often than the keys do.
#[derive(Default)]
pub struct Hinted {
    was_popup_open: Option<bool>,
    hints: (Vec<Hint>, Vec<Hint>),
}

/// Draws the row, fitted to the slot it is drawn in.
pub fn show_hints(
    holding: Holding,
    (preferences, transport): (Res<Preferences>, Res<Transport>),
    (look, mut targets): (Look, ResMut<HintTargets>),
    mut hinted: Local<Hinted>,
    (areas, mut slots): (Query<(&Slot, Ref<UiArea>)>, Query<(&Slot, &mut UiWidget)>),
) {
    let Some(area) = placement(&areas, Slot::Hints) else {
        return;
    };
    let is_popup_open = holding.is_popup_open();
    let are_hints_stale = holding.keyboard.is_changed()
        || holding.available.is_changed()
        || look.is_changed()
        || holding.keys.is_changed()
        || holding.flow.is_changed()
        || hinted.was_popup_open != Some(is_popup_open);
    // Only a finger's play button follows the voice.
    let is_sounding_moved = transport.is_changed() && preferences.settings().touch;
    let is_moved = preferences.is_changed() || is_sounding_moved || area.is_changed();
    if !are_hints_stale && !is_moved {
        return;
    }
    let holder = holding.keyboard.holder();
    if are_hints_stale {
        hinted.was_popup_open = Some(is_popup_open);
        let orientation = holding.flow.orientation();
        let bindings: Vec<Binding> = (holding.keys.bindings().iter().copied())
            .filter(|binding| is_live(binding, preferences.screen(), orientation))
            .collect();
        hinted.hints = hints_for(holder, is_popup_open, &holding.available, &bindings);
    }
    let (row, pressed) = if preferences.settings().touch {
        let is_sounding = transport.is_sounding();
        let (buttons, more) = touch_buttons(&hinted.hints.0, holder, is_popup_open, is_sounding);
        let globals = global_buttons(&hinted.hints.1);
        touch_row(buttons, more, globals, fixed(*area), &look.theme())
    } else {
        keyboard_row(hinted.hints.clone(), fixed(*area), &look.theme())
    };
    targets.0 = pressed;
    draw_in(&mut slots, Slot::Hints, row);
}

/// The row laid out for the keyboard in `area`, and where each key was
/// drawn.
fn keyboard_row(
    hints: (Vec<Hint>, Vec<Hint>),
    area: Rect,
    theme: &Theme,
) -> (UiWidget, Vec<(Rect, Press)>) {
    let fitted = fitted(hints, area.width);
    let globals_at =
        (area.x + area.width).saturating_sub(display_width(EDGE) + run_width(&fitted.globals));
    let mut targets = run_targets(&fitted.hints, area.x + display_width(EDGE), area.y);
    targets.extend(run_targets(&fitted.globals, globals_at, area.y));
    let row = HintRow {
        hints: Line::from([vec![Span::raw(EDGE)], run_spans(&fitted.hints, theme)].concat()),
        globals: Line::from([run_spans(&fitted.globals, theme), vec![Span::raw(EDGE)]].concat())
            .right_aligned(),
    };
    (UiWidget::new(row), targets)
}

/// Where each key of a run of hints starting at `x` is drawn on row `y`,
/// and what a click there does; a click on a hint's word runs its first
/// key.
fn run_targets(hints: &[Hint], mut x: u16, y: u16) -> Vec<(Rect, Press)> {
    let mut targets = Vec::new();
    for hint in hints {
        for ((start, end), (_, press)) in hint.spans.iter().zip(&hint.keys) {
            targets.push((Rect::new(x + start, y, end - start, 1), *press));
        }
        let keys = display_width(&hint.spelled);
        if let Some((_, press)) = hint.keys.first() {
            targets.push((Rect::new(x + keys, y, hint.width - keys, 1), *press));
        }
        x += hint.width + display_width(HINT_GAP);
    }
    targets
}

/// A run of hints as it is drawn: each its keys in the key's style, then
/// its word.
fn run_spans(hints: &[Hint], theme: &Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (at, hint) in hints.iter().enumerate() {
        if at > 0 {
            spans.push(Span::raw(HINT_GAP));
        }
        spans.push(Span::styled(hint.keys().to_owned(), theme.hint_key));
        spans.push(Span::raw(format!("{EDGE}{}", hint.word)));
    }
    spans
}

#[derive(Debug)]
struct HintRow {
    hints: Line<'static>,
    globals: Line<'static>,
}

impl TerminalWidget for HintRow {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        Widget::render(&self.hints, area, buffer);
        Widget::render(&self.globals, area, buffer);
    }
}

#[cfg(test)]
mod tests;
