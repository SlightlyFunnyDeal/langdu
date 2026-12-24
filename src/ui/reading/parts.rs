//! The parts of the focused word: the dictionary words inside it, which a
//! reader steps through to see what 天 and 氣 mean apart from 天氣.

use std::ops::Range;

use crate::common::command::argument::Direction;
use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::{In, Res, ResMut};

use crate::ui::reading::layout::Orientation;
use crate::ui::reading::navigate::{Focus, Step, direction_in, step};
use crate::ui::reading::page::Paged;
use crate::ui::reading::state::Reading;

/// Every dictionary word inside the word at `word` but the whole of it, as
/// spans of the text, in [`Reader::parts`]'s order.
///
/// [`Reader::parts`]: crate::reader::Reader::parts
#[must_use]
pub fn parts(reading: &Reading, word: &Range<usize>) -> Vec<Range<usize>> {
    reading
        .reader()
        .parts(reading.word(word))
        .into_iter()
        .map(|part| word.start + part.start..word.start + part.end)
        .collect()
}

/// The longest part of the word at `word` that starts at `byte`; none on
/// its first character, which is the whole word's. It is what a click on
/// that character means.
#[must_use]
pub fn longest_at(reading: &Reading, word: &Range<usize>, byte: usize) -> Option<Range<usize>> {
    if byte == word.start {
        return None;
    }
    parts(reading, word)
        .into_iter()
        .find(|part| part.start == byte)
}

/// The part an arrow moves `current` to, the parts lying left to right:
/// from the whole word, the part on the side it points - the first going
/// back, the last going onward - and from a part, the one beside it that
/// way, off either end being the whole word again. `None` is the whole word.
fn stepped(
    parts: &[Range<usize>],
    current: Option<&Range<usize>>,
    onward: bool,
) -> Option<Range<usize>> {
    let at = current.and_then(|part| parts.iter().position(|held| held == part));
    let next = match (at, onward) {
        (None, true) => parts.len().checked_sub(1),
        (None, false) => Some(0),
        (Some(at), true) => Some(at + 1),
        (Some(at), false) => at.checked_sub(1),
    };
    next.and_then(|index| parts.get(index)).cloned()
}

/// Whether an arrow steps onward through the parts or back; `None` where it
/// crosses the lines, which no part lies across.
pub const fn onward(direction: Direction, orientation: Orientation) -> Option<bool> {
    match step(direction, orientation) {
        Step::Advance => Some(true),
        Step::Retreat => Some(false),
        Step::CrossOn | Step::CrossBack => None,
    }
}

/// Steps the focus through the parts of its word the way it is pointed:
/// the arrow that moves the focus onward a word moves it towards the end of
/// the word, and the one moving it back towards the start.
pub fn step_part(
    In(args): In<Args>,
    reading: Res<Reading>,
    context: Paged,
    mut focus: ResMut<Focus>,
) -> Outcome {
    let direction = match direction_in(&args) {
        Ok(direction) => direction,
        Err(refused) => return refused,
    };
    let Some(onward) = onward(direction, context.orientation()) else {
        return Outcome::Done;
    };
    let Some(word) = focus.word(&reading) else {
        return Outcome::Done;
    };
    let parts = parts(&reading, &word);
    if !parts.is_empty() {
        let part = stepped(&parts, focus.part(), onward);
        focus.narrow_to(part);
    }
    Outcome::Done
}

#[cfg(test)]
mod tests;
