//! The band under the page: what the sentence in hand says in English.
//!
//! A pane inside the reader rather than a screen of its own, for the reason
//! the contents list is one: a reader checking what a sentence means has
//! not stopped reading. It takes its rows from the page, which lays itself
//! out again over what is left the way it does for a resize.
//!
//! What it shows follows the sentence in hand - the voice's while a reading
//! is under way, the reader's own otherwise - so it moves with whichever of
//! the two the reader is steering by, without a key of its own.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Commands, Query, Ref, Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};
use bevy_ui::Node;
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_core::widgets::Widget;
use plurimus::widget::{TerminalWidget, UiArea, UiWidget};

use crate::client::fetch::Fetchable;
use crate::common::command::{Args, Outcome, no_translator, reading};
use crate::ui::book::opened::Opened;
use crate::ui::book::pieces::{Pieces, WantPiece, called};
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::layout::{Slot, draw_in, fixed, placement, set_display};
use crate::ui::chrome::overlay::blank;
use crate::ui::chrome::theme::Theme;
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::queue::queueing::Queue;
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::welcome::Equipment;
use crate::ui::reading::wrap::wrapped;
use crate::ui::settings::{Preferences, SaidIn, Screen};
use crate::ui::voice::cache::TranslationCache;
use rust_i18n::t;

use crate::ui::voice::speech::Speech;
use crate::ui::voice::transport::Transport;

mod again;
#[cfg(test)]
mod tests;

pub use again::retranslate_sentence;

/// Rows the pane takes from the page: a rule, and three of English.
///
/// Three is what a sentence of ordinary length renders into at a terminal's
/// width, so most translations are shown whole and the rest scroll.
pub const PANE_ROWS: u16 = 4;

/// Rows of those that carry text.
const TEXT_ROWS: usize = PANE_ROWS as usize - 1;

/// What it says while the sentence is still being translated.
fn waiting() -> String {
    t!("translation.waiting").into_owned()
}

/// What it says of a sentence nothing has been asked about.
fn unasked() -> String {
    t!("translation.unasked").into_owned()
}

/// What the last row ends with when there is more below it.
const MORE: &str = " ⌄";

/// Whether the pane is showing.
///
/// Apart from [`Scrolled`] deliberately, and for the reason [`Flow`] and
/// [`View`](crate::ui::reading::page::View) are apart: this is what the page is
/// laid out against, and holding the two together laid the whole chapter
/// out again every time a paging key moved a translation by a line.
///
/// [`Flow`]: crate::ui::reading::page::Flow
#[derive(Debug, Default, Resource)]
pub struct Pane {
    is_open: bool,
}

impl Pane {
    /// Whether it is showing.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.is_open
    }
}

/// How far down a translation too long for the band has been scrolled.
#[derive(Debug, Default, Resource)]
pub struct Scrolled {
    offset: usize,
    /// The furthest the offset goes: the last full band of what was drawn.
    last: usize,
    /// Which sentence the offset belongs to, so that moving to another
    /// starts at its top rather than part way down.
    shown: Option<usize>,
}

impl Scrolled {
    /// Scrolls by a line, as far as the last full band.
    pub const fn scroll(&mut self, forward: bool) {
        if !forward {
            self.offset = self.offset.saturating_sub(1);
        } else if self.offset < self.last {
            self.offset += 1;
        }
    }

    /// Whether there is more than the band shows at once.
    ///
    /// A paging key then means the pane before the page for the reason it
    /// means an open definition first: both are asking for more of what is
    /// on screen, and this is the nearer of the two.
    pub const fn is_scrollable(&self) -> bool {
        self.last > 0
    }
}

/// Lays the band out under the page while the pane is open, and gives its
/// rows back to the page while it is not.
pub fn fit_pane(pane: Res<Pane>, mut slots: Query<(&Slot, &mut Node)>) {
    if !pane.is_changed() {
        return;
    }
    for (slot, mut node) in &mut slots {
        if *slot == Slot::Translation {
            set_display(&mut node, pane.is_open());
        }
    }
}

/// What the pane needs of the reader beyond the sentence itself.
#[derive(SystemParam)]
pub struct Translating<'w> {
    pane: Res<'w, Pane>,
    scrolled: ResMut<'w, Scrolled>,
    translations: Res<'w, TranslationCache>,
    speech: Res<'w, Speech>,
    jobs: Res<'w, Jobs>,
    opened: Res<'w, Opened>,
    theme: Res<'w, Theme>,
    equipment: Res<'w, Equipment>,
    pieces: Res<'w, Pieces>,
    keys: Res<'w, Keys>,
    said_in: Res<'w, SaidIn>,
    preferences: Res<'w, Preferences>,
}

impl Translating<'_> {
    fn is_changed(&self) -> bool {
        self.pane.is_changed()
            || self.scrolled.is_changed()
            || self.translations.is_changed()
            || self.speech.is_changed()
            || self.jobs.is_changed()
            || self.theme.is_changed()
            || self.said_in.is_changed()
            || self.equipment.is_changed()
            || (self.pieces.is_changed() && self.equipment.translator.lacking().is_some())
    }

    /// What the pane says of `sentence`: its English, or why there is none
    /// to show.
    fn says(&self, sentence: Option<&str>) -> String {
        if sentence.is_some_and(|held| self.jobs.is_retranslating(held)) {
            return waiting();
        }
        // A book may carry its English, and what was translated before is
        // kept, so neither waits on there being a translator now.
        if let Some(english) = sentence.and_then(|held| self.translations.english(held)) {
            return english.to_owned();
        }
        if self.speech.translator().is_usable() {
            return sentence.map_or_else(String::new, |sentence| self.waiting_for(sentence));
        }
        if let Some(what) = self.equipment.translator.lacking() {
            return self.missing(what);
        }
        if self.preferences.screen() == Screen::Page {
            return t!("translation.installed").into_owned();
        }
        let Some(fetch) = self.equipment.translator.fetch else {
            return no_translator();
        };
        t!(
            "translation.no-translator",
            missing = no_translator(),
            command = fetch.fetch_line()
        )
        .into_owned()
    }

    /// What is said where `what` has to be fetched first: how far it has
    /// got, or the key that offers it.
    fn missing(&self, what: Fetchable) -> String {
        let name = called(what);
        if let Some(underway) = self.pieces.underway(what) {
            let progress = underway.label();
            return t!("translation.arriving", name = name, progress = progress).into_owned();
        }
        let key = self.keys.named_for(reading::TRANSLATION_TOGGLE.name);
        t!("translation.missing", name = name, key = key).into_owned()
    }

    /// What a sentence with no English yet is waiting on.
    ///
    /// Whether the queue is working its chapter rather than merely holding
    /// a row for it: a job the reader has held, or one that gave the
    /// sentence up, will never bring an answer, and saying 翻譯中 of it
    /// would be a band that waits forever.
    fn waiting_for(&self, sentence: &str) -> String {
        let working = self
            .jobs
            .is_working(self.opened.index(), JobKind::Translate);
        if working || self.translations.holds(sentence) {
            waiting()
        } else {
            unasked()
        }
    }
}

/// Draws the pane, while it is open.
pub fn show_translation(
    focused: Focused,
    transport: Res<Transport>,
    mut translating: Translating,
    areas: Query<(&Slot, Ref<UiArea>)>,
    mut slots: Query<(&Slot, &mut UiWidget)>,
) {
    let Some(area) = placement(&areas, Slot::Translation) else {
        return;
    };
    // Closed, it has no width to wrap to.
    let width = fixed(*area).width;
    if width == 0 {
        return;
    }
    if !area.is_changed()
        && !focused.is_changed()
        && !transport.is_changed()
        && !translating.is_changed()
    {
        return;
    }
    let said = translating.says(sentence_in_hand(&focused, &transport));
    let lines = wrapped(&[said], width);
    let scrolled = &mut *translating.scrolled;
    scrolled.last = lines.len().saturating_sub(TEXT_ROWS);
    scrolled.offset = scrolled.offset.min(scrolled.last);
    let offset = scrolled.offset;

    draw_in(
        &mut slots,
        Slot::Translation,
        UiWidget::new(TranslationView {
            lines: lines.iter().skip(offset).take(TEXT_ROWS).cloned().collect(),
            has_more: lines.len() > offset + TEXT_ROWS,
            text: translating.theme.translation,
            rule: translating.theme.pane_rule,
        }),
    );
}

/// The sentence the pane is about, as the text of it.
fn sentence_in_hand<'a>(focused: &'a Focused, transport: &Transport) -> Option<&'a str> {
    let at = transport.sentence_in_hand(focused)?;
    let reading = focused.reading();
    Some(reading.word(&reading.sentence_span(at)?))
}

/// Keeps the offset with the sentence it belongs to, and brings a stored
/// translation into memory so that drawing one opens no file.
///
/// The cache is taken mutably only where there is a file to read: it is
/// what the pane is drawn from, and a borrow every frame would rebuild the
/// screen sixty times a second over a sentence that had not changed.
pub fn read_translations(
    focused: Focused,
    transport: Res<Transport>,
    pane: Res<Pane>,
    mut scrolled: ResMut<Scrolled>,
    mut translations: ResMut<TranslationCache>,
) {
    if !pane.is_open() {
        return;
    }
    let at = transport.sentence_in_hand(&focused);
    // Neither answer can have changed otherwise, and both are asked once a
    // frame for as long as the pane is open.
    if scrolled.shown == at && !translations.is_changed() {
        return;
    }
    if scrolled.shown != at {
        scrolled.shown = at;
        scrolled.offset = 0;
    }
    let Some(sentence) = sentence_in_hand(&focused, &transport) else {
        return;
    };
    if translations.english(sentence).is_none() && translations.holds(sentence) {
        translations.read_in(sentence);
    }
}

/// What the pane holds and what it opens over, for the key that toggles it.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    pane: ResMut<'w, Pane>,
    scrolled: ResMut<'w, Scrolled>,
    speech: Res<'w, Speech>,
    equipment: Res<'w, Equipment>,
    pieces: Res<'w, Pieces>,
    wants: MessageWriter<'w, WantPiece>,
    commands: Commands<'w, 's>,
}

/// Shows the English of the sentence in hand, or puts the pane away.
///
/// Opening it over a sentence nothing has translated asks for the open
/// chapter, the way pressing play asks for it: a pane that opened onto
/// nothing and waited to be told a second time would be a key that appears
/// not to work. Following the focus afterwards asks for nothing, which is
/// what keeps translation something the reader asked for. Where the sentence
/// has no English and nothing to give it one, what is missing is offered.
pub fn toggle_pane(
    _: In<Args>,
    mut opening: Opening,
    focused: Focused,
    transport: Res<Transport>,
    translations: Res<TranslationCache>,
) -> Outcome {
    if opening.pane.is_open {
        opening.pane.is_open = false;
        return Outcome::Done;
    }
    opening.pane.is_open = true;
    opening.scrolled.offset = 0;
    let has_english =
        sentence_in_hand(&focused, &transport).is_none_or(|sentence| translations.holds(sentence));
    if has_english {
        return Outcome::Done;
    }
    let lacking = opening.equipment.translator.lacking();
    if let Some(what) = lacking.filter(|what| opening.pieces.underway(*what).is_none()) {
        opening.wants.write(WantPiece::of(what));
    } else if opening.speech.translator().is_usable() {
        opening.commands.run_system_cached(want_english);
    }
    Outcome::Done
}

/// Asks for the open chapter's English while the pane stands open over a
/// sentence with none.
pub fn want_english(
    pane: Res<Pane>,
    translations: Res<TranslationCache>,
    focused: Focused,
    transport: Res<Transport>,
    mut queue: Queue,
) {
    let is_wanting = pane.is_open()
        && sentence_in_hand(&focused, &transport)
            .is_some_and(|sentence| !translations.holds(sentence));
    if is_wanting {
        queue.want_open_chapter(JobKind::Translate);
    }
}

/// The pane as it is drawn: a rule, then what there is room for of the
/// English under it.
#[derive(Debug)]
struct TranslationView {
    lines: Vec<String>,
    /// Whether more of the translation follows the rows shown, which the
    /// last row says so that a reader knows to page.
    has_more: bool,
    text: Style,
    rule: Style,
}

impl TerminalWidget for TranslationView {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        // Nothing else draws these rows, so what the pane leaves unwritten
        // is whatever the page had there before it opened.
        blank(area, buffer);
        if area.height == 0 {
            return;
        }
        let rule = "─".repeat(area.width as usize);
        Widget::render(
            Line::styled(rule, self.rule),
            Rect::new(area.x, area.y, area.width, 1),
            buffer,
        );
        for (row, line) in self.lines.iter().enumerate() {
            let last = self.has_more && row + 1 == self.lines.len();
            let written = if last {
                format!("{line}{MORE}")
            } else {
                line.clone()
            };
            let at = Rect::new(area.x, area.y + 1 + row as u16, area.width, 1);
            Widget::render(Line::styled(written, self.text), at, buffer);
        }
    }
}
