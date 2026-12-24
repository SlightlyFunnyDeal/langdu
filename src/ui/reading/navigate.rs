//! Moving the focus from word to word, and keeping the page under it.

use std::ops::Range;

use crate::reader::Found;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};

use plurimus::ratatui_core::layout::Position;

use crate::common::command::argument::Direction;
use crate::common::command::{Args, Outcome, spellings};
use crate::ui::book::library::Library;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::reading::layout::{Orientation, Page, PlacedUnit};
use crate::ui::reading::page::Paged;
use crate::ui::reading::state::Reading;
use crate::ui::reading::stride::page_line;
use rust_i18n::t;

/// Which word the reader is looking at, and the part of it, if a part.
#[derive(Debug, Default, Resource)]
pub struct Focus {
    index: Option<usize>,
    /// A dictionary word inside the focused one, as a span of the text,
    /// which everything showing the word shows in its place.
    part: Option<Range<usize>>,
}

impl Focus {
    /// Which word it rests on.
    #[must_use]
    pub const fn index(&self) -> Option<usize> {
        self.index
    }

    /// Puts it on the word at `index`.
    ///
    /// Call it only where the focus has actually moved: what marks this
    /// resource changed is the borrow rather than the write, and the page,
    /// the word being spoken, and the hint row are all rebuilt from it
    /// having changed.
    pub const fn move_to(&mut self, index: usize) {
        self.index = Some(index);
        self.part = None;
    }

    /// Narrows it to `part` of the word it rests on, or widens it to the
    /// whole word again with none; the same rule as [`Self::move_to`] for
    /// when to call it.
    pub const fn narrow_to(&mut self, part: Option<Range<usize>>) {
        self.part = part;
    }

    /// The part it rests on, if it rests on a part.
    #[must_use]
    pub const fn part(&self) -> Option<&Range<usize>> {
        self.part.as_ref()
    }

    /// The whole word it rests on.
    pub fn word(&self, reading: &Reading) -> Option<Range<usize>> {
        reading.focusable().get(self.index?).cloned()
    }

    /// The span it rests on: the part, else the word. A part is only
    /// answered inside the word it narrows, since a new text is read before
    /// [`reset_focus`] lets the old one's part go.
    pub fn span(&self, reading: &Reading) -> Option<Range<usize>> {
        let word = self.word(reading)?;
        let text = reading.document().text();
        let part = self.part.clone().filter(|part| {
            word.start <= part.start && part.end <= word.end && text.get(part.clone()).is_some()
        });
        Some(part.unwrap_or(word))
    }
}

/// The word the focus rests on, and what the dictionary holds for it.
#[derive(SystemParam)]
pub struct Focused<'w> {
    reading: Res<'w, Reading>,
    focus: Res<'w, Focus>,
}

impl Focused<'_> {
    /// Whether either half of it moved this frame.
    pub fn is_changed(&self) -> bool {
        self.reading.is_changed() || self.focus.is_changed()
    }

    /// Where in the text it sits.
    pub fn span(&self) -> Option<Range<usize>> {
        self.focus.span(&self.reading)
    }

    /// The whole word it rests on, a part chosen inside it or not.
    pub fn word_span(&self) -> Option<Range<usize>> {
        self.focus.word(&self.reading)
    }

    /// Whether it is on the chapter's first word, where opening one puts it.
    pub fn is_at_start(&self) -> bool {
        self.focus.index() == Some(0)
    }

    /// The whole text being read.
    pub fn text(&self) -> &str {
        self.reading.document().text()
    }

    /// The chapter being read, for what a page has to say about it.
    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    /// Which sentence the focus is in.
    pub fn sentence_index(&self) -> Option<usize> {
        self.reading.document().sentence_at(self.span()?.start)
    }

    /// The headings of the text that `drawn` reaches, which is what a
    /// page picks out apart from the running text around it.
    pub fn headings_over(&self, drawn: Range<usize>) -> impl Iterator<Item = Range<usize>> {
        self.reading
            .headings()
            .iter()
            .filter(move |span| span.start < drawn.end && drawn.start < span.end)
            .cloned()
    }

    /// The word, as it reads.
    pub fn word(&self) -> Option<&str> {
        Some(self.reading.word(&self.span()?))
    }

    /// What each dictionary holds for it, in the order `order` names them.
    pub fn found(&self, order: &[&str]) -> Vec<Found<'_>> {
        self.word()
            .map(|word| self.reading.reader().look_up(word, order))
            .unwrap_or_default()
    }
}

/// What a movement asks for once the orientation is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// The next word in reading order.
    Advance,
    /// The word before it.
    Retreat,
    /// The nearest word one line further into the text.
    CrossOn,
    /// The nearest word one line back.
    CrossBack,
}

impl Step {
    /// Whether it goes on into the text rather than back.
    pub(crate) const fn is_onward(self) -> bool {
        matches!(self, Self::Advance | Self::CrossOn)
    }
}

/// What an arrow means, which is where it points rather than where the
/// text runs: the hand follows the eye in either orientation.
pub(crate) const fn step(direction: Direction, orientation: Orientation) -> Step {
    match (orientation, direction) {
        (Orientation::Horizontal, Direction::Right) | (Orientation::Vertical, Direction::Down) => {
            Step::Advance
        }
        (Orientation::Horizontal, Direction::Left) | (Orientation::Vertical, Direction::Up) => {
            Step::Retreat
        }
        (Orientation::Horizontal, Direction::Down) | (Orientation::Vertical, Direction::Left) => {
            Step::CrossOn
        }
        (Orientation::Horizontal, Direction::Up) | (Orientation::Vertical, Direction::Right) => {
            Step::CrossBack
        }
    }
}

/// Puts the focus on the first word whenever a new text is read.
pub fn reset_focus(reading: Res<Reading>, mut focus: ResMut<Focus>) {
    if !reading.is_changed() {
        return;
    }
    focus.index = (!reading.focusable().is_empty()).then_some(0);
    focus.part = None;
}

/// The direction a line asks for, or what it is refused with: none
/// given, or one that is not a direction.
pub(crate) fn direction_in(args: &Args) -> Result<Direction, Outcome> {
    let Some(written) = args.positional(0) else {
        return Err(Outcome::refused(t!(
            "focus.which-way",
            offered = spellings(&Direction::SPELLINGS)
        )));
    };
    Direction::named(written)
        .ok_or_else(|| Outcome::refused(t!("focus.no-such-direction", written = written)))
}

/// Moves the focus one word the way it is pointed, into the chapter beside
/// when it runs off this one's edge, or turns the page that way onto a page
/// with no word to focus, such as one that is only a picture, or in a
/// chapter with none, such as a cover.
pub fn move_focus(
    In(args): In<Args>,
    context: Paged,
    mut library: Library,
    mut focus: ResMut<Focus>,
    (registry, mut commands): (Res<Registry>, Commands),
) -> Outcome {
    let direction = match direction_in(&args) {
        Ok(direction) => direction,
        Err(refused) => return refused,
    };
    let step = step(direction, context.orientation());
    let Some(index) = focus.index else {
        registry.run_line(&mut commands, page_line(step));
        return Outcome::Done;
    };
    match context.stepped(library.reading(), index, step) {
        // Onto the word focused already, from a page that does not hold it,
        // is set again all the same, for the page to follow it back.
        Stepped::To(moved) => focus.move_to(moved),
        Stepped::Turn => registry.run_line(&mut commands, page_line(step)),
        // The book's own ends refuse, and an arrow stops there without a word.
        Stepped::Off => {
            let _ = library.cross(step.is_onward());
        }
    }
    Outcome::Done
}

/// Where one step of the focus leads.
enum Stepped {
    /// To this word.
    To(usize),
    /// To the page beside, which holds no word for the focus to rest on.
    Turn,
    /// Off the chapter's edge.
    Off,
}

/// The focusable word `unit` draws, if it draws one.
pub fn word_starting_in(reading: &Reading, unit: &PlacedUnit) -> Option<usize> {
    let words = reading.focusable();
    let from = words.partition_point(|span| span.start < unit.span.start);
    words
        .get(from)
        .filter(|span| span.start < unit.span.end)
        .map(|_| from)
}

impl Paged<'_, '_> {
    /// Where one step from `index` leads.
    fn stepped(&self, reading: &Reading, index: usize, step: Step) -> Stepped {
        let onward = step.is_onward();
        let to = |word: Option<usize>| word.map_or(Stepped::Off, Stepped::To);
        match step {
            Step::Advance => to(Some(index + 1).filter(|next| *next < reading.focusable().len())),
            Step::Retreat => to(index.checked_sub(1)),
            Step::CrossOn | Step::CrossBack => match self.crossed(reading, index, onward) {
                Some(found) => Stepped::To(found),
                None if self.pages.beside(self.view.index(), onward).is_none() => Stepped::Off,
                None => Stepped::Turn,
            },
        }
    }

    /// The nearest word on the next line beside the focused one that holds
    /// a word: the blank line around a heading, and a line holding only a
    /// mark or a closing quote, are passed over.
    ///
    /// A page with no such line left hands the search to the page it
    /// turns to rather than stopping at the edge. A page on screen that does
    /// not hold the focus - one turned to for its picture, or by the voice -
    /// is searched from its edge, as near the focused word's place along its
    /// line; a picture's page has no such line, and hands it on.
    fn crossed(&self, reading: &Reading, index: usize, onward: bool) -> Option<usize> {
        let span = reading.focusable().get(index)?;
        let page = self.page()?;
        let unit = page.unit_at(span.start);
        let held = || {
            let page = self.pages.get(self.pages.holding(span.start)?)?;
            page.unit_at(span.start)
        };
        let along = unit.or_else(held).map_or(0, |unit| self.along(unit.start));

        let from = unit.map(|unit| unit.line);
        if let Some(line) = worded_line_past(reading, page, from, onward) {
            return self.nearest(reading, page, line, along);
        }

        let page = self
            .pages
            .get(self.pages.beside(self.view.index(), onward)?)?;
        let line = worded_line_past(reading, page, None, onward)?;
        self.nearest(reading, page, line, along)
    }

    /// The first word a focus may rest on on the focused word's line, or
    /// the last, in reading order in either orientation.
    pub(crate) fn line_edge(&self, reading: &Reading, index: usize, is_end: bool) -> Option<usize> {
        let span = reading.focusable().get(index)?;
        let page = self.page()?;
        let line = page.unit_at(span.start)?.line;
        self.nearest(reading, page, line, if is_end { u16::MAX } else { 0 })
    }

    /// The focusable word on `line` whose start is closest to `along`.
    fn nearest(&self, reading: &Reading, page: &Page, line: u16, along: u16) -> Option<usize> {
        page.units
            .iter()
            .filter(|unit| unit.line == line)
            .filter_map(|unit| {
                let index = word_starting_in(reading, unit)?;
                Some((index, self.along(unit.start).abs_diff(along)))
            })
            .min_by_key(|(_, distance)| *distance)
            .map(|(index, _)| index)
    }

    /// How far along its line a cell sits, in the axis the text runs.
    fn along(&self, position: Position) -> u16 {
        match self.orientation() {
            Orientation::Horizontal => position.x,
            Orientation::Vertical => position.y,
        }
    }
}

/// The first line of `page` past `from`, going `onward` or back, that
/// holds a focusable word; past none, the page's first or last such line.
fn worded_line_past(
    reading: &Reading,
    page: &Page,
    from: Option<u16>,
    onward: bool,
) -> Option<u16> {
    let mut worded = page
        .units
        .iter()
        .filter(|unit| word_starting_in(reading, unit).is_some())
        .map(|unit| unit.line);
    if onward {
        worded.find(|&line| from.is_none_or(|from| line > from))
    } else {
        worded
            .rev()
            .find(|&line| from.is_none_or(|from| line < from))
    }
}

/// The first word of the nearest sentence on or back from the focused one
/// that holds a word: one holding none - a closing quote alone on its line
/// - is passed over rather than stopped at.
///
/// None where no sentence lies beyond, which is the chapter's edge.
pub fn neighbouring_sentence(reading: &Reading, index: usize, onward: bool) -> Option<usize> {
    let words = reading.focusable();
    let document = reading.document();
    let span = words
        .get(index)
        .and_then(|word| document.sentence_at(word.start))
        .and_then(|at| document.sentences().get(at))?
        .span();
    let near = if onward {
        Some(words.partition_point(|word| word.start < span.end))
    } else {
        words
            .partition_point(|word| word.start < span.start)
            .checked_sub(1)
    };
    let start = near
        .and_then(|at| words.get(at))
        .and_then(|word| document.sentence_at(word.start))
        .and_then(|at| document.sentences().get(at))?
        .span()
        .start;
    Some(words.partition_point(|word| word.start < start))
}

#[cfg(test)]
mod tests;
