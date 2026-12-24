//! The silence around a sentence: time to say it back, and time to look at
//! a picture no word is on the page with.
//!
//! It is played rather than waited for, in the clip's own buffer, so a
//! pause holds it, a seek leaves it, and the position runs on through it:
//! which picture is showing is only a question of how far the sink is.

use std::ops::Range;
use std::time::Duration;

use bevy_ecs::prelude::Res;
use bevy_ecs::system::SystemParam;

use crate::reader::Sentence;
use crate::ui::reading::layout::{Page, PlacedUnit};
use crate::ui::reading::page::Pages;
use crate::ui::reading::paging::first_word;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::voice::drills::Drills;
use crate::ui::voice::playback::Silence;
use crate::ui::voice::transport::Entry;

/// How long each picture is shown.
pub const PICTURE_REST: Duration = Duration::from_secs(3);

/// What is rested on around a sentence, or in place of one in a chapter
/// that has none.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Rests {
    /// How many pictures are shown before it.
    before: usize,
    /// Whether it is then left as long as it sounded, to be said back.
    is_shadowed: bool,
    /// How many pictures are shown after that.
    after: usize,
}

/// A picture being rested on, counted from the first on its side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// One before the sentence.
    Before(usize),
    /// One after it.
    After(usize),
}

impl Shown {
    /// The page it is on, `text` being the page of the sentence, if there
    /// is one. Laid out again since, a chapter may have fewer than the rest
    /// was made for, and the last of them stands in.
    pub fn page(self, reading: &Reading, pages: &Pages, text: Option<usize>) -> Option<usize> {
        match self {
            Self::Before(at) => {
                let text = text.unwrap_or(pages.count());
                pictures_before(reading, pages, text).take(at + 1).last()
            }
            Self::After(at) => pictures_after(reading, pages, text?).take(at + 1).last(),
        }
    }
}

impl Rests {
    /// Whether there is nothing to rest on.
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// How long the pictures before the sentence are shown, which is how
    /// far into the sink it starts.
    pub fn lead(self) -> Duration {
        PICTURE_REST * self.before as u32
    }

    /// The silence around a sentence sounding for `speech`.
    pub fn around(self, speech: Duration) -> Silence {
        Silence {
            before: self.lead(),
            after: self.said_back(speech) + PICTURE_REST * self.after as u32,
        }
    }

    /// Which picture is showing `position` into the sink, the sentence in it
    /// sounding for `speech`.
    pub fn picture_at(self, position: Duration, speech: Duration) -> Option<Shown> {
        let nth = |shown_for: Duration| (shown_for.as_millis() / PICTURE_REST.as_millis()) as usize;
        let Some(spoken) = position.checked_sub(self.lead()) else {
            return Some(Shown::Before(nth(position)));
        };
        let shown_for = spoken.checked_sub(speech + self.said_back(speech))?;
        let last = self.after.checked_sub(1)?;
        Some(Shown::After(last.min(nth(shown_for))))
    }

    const fn said_back(self, speech: Duration) -> Duration {
        if self.is_shadowed {
            speech
        } else {
            Duration::ZERO
        }
    }
}

/// What says how a sentence about to be read is rested on.
#[derive(SystemParam)]
pub struct Resting<'w> {
    drills: Res<'w, Drills>,
    preferences: Res<'w, Preferences>,
    reading: Res<'w, Reading>,
    pages: Res<'w, Pages>,
}

impl Resting<'_> {
    /// What the sentence at `index`, begun at `entry`, is rested on around.
    /// The pictures after its page wait for the last sentence on it, and one
    /// that loops is followed by itself, so by no picture.
    pub fn around(&self, index: usize, entry: Entry) -> Rests {
        let rests = Rests {
            is_shadowed: self.drills.is_shadowing(),
            ..Rests::default()
        };
        if !self.is_pictured() {
            return rests;
        }
        let page_of = |word: Option<&Range<usize>>| self.pages.holding(word?.start);
        let words = self.words_of(index);
        let starts_on = page_of(words.first()).filter(|_| entry == Entry::Pictures);
        let next_on = page_of(self.words_of(index + 1).first());
        let ends_on = page_of(words.last())
            .filter(|page| next_on != Some(*page) && !self.drills.is_looping());
        Rests {
            before: starts_on.map_or(0, |page| self.count_before(page)),
            after: ends_on.map_or(0, |page| {
                pictures_after(&self.reading, &self.pages, page).count()
            }),
            ..rests
        }
    }

    /// What a chapter with no sentence is rested on: each of its pictures.
    pub fn alone(&self) -> Rests {
        let before = if self.is_pictured() {
            self.count_before(self.pages.count())
        } else {
            0
        };
        Rests {
            before,
            ..Rests::default()
        }
    }

    fn is_pictured(&self) -> bool {
        self.preferences.settings().picture_pause
    }

    fn count_before(&self, page: usize) -> usize {
        pictures_before(&self.reading, &self.pages, page).count()
    }

    fn words_of(&self, index: usize) -> &[Range<usize>] {
        let sentence = self.reading.document().sentences().get(index);
        sentence.map_or(&[], Sentence::words)
    }
}

/// The pages straight after `page` that hold a picture and no word, in
/// order: what is turned past between two pages of text.
fn pictures_after(reading: &Reading, pages: &Pages, page: usize) -> impl Iterator<Item = usize> {
    (page + 1..pages.count()).take_while(|at| is_pictured(reading, pages.get(*at)))
}

/// The pages before `page` that hold a picture and no word, in order:
/// before a chapter's first page of text, what it opens on.
fn pictures_before(reading: &Reading, pages: &Pages, page: usize) -> impl Iterator<Item = usize> {
    (0..page).filter(|at| is_pictured(reading, pages.get(*at)))
}

/// Whether `page` holds a picture and no word.
fn is_pictured(reading: &Reading, page: Option<&Page>) -> bool {
    page.is_some_and(|page| {
        page.units
            .iter()
            .any(|unit| PlacedUnit::picture(unit).is_some())
            && first_word(reading, page).is_none()
    })
}

#[cfg(test)]
mod tests {
    use super::{PICTURE_REST, Rests, Shown};
    use std::time::Duration;

    const SPEECH: Duration = Duration::from_secs(2);

    #[test]
    fn a_rest_is_the_time_to_say_it_back_then_the_pictures() {
        let after = |is_shadowed, after| {
            let rests = Rests {
                is_shadowed,
                after,
                ..Rests::default()
            };
            assert_eq!(rests.around(SPEECH).before, Duration::ZERO);
            rests.around(SPEECH).after
        };
        assert_eq!(after(false, 0), Duration::ZERO);
        assert_eq!(after(true, 0), SPEECH);
        assert_eq!(after(false, 2), PICTURE_REST * 2);
        assert_eq!(after(true, 1), SPEECH + PICTURE_REST);
    }

    /// The last is shown to the end, though the sink runs a little past.
    #[test]
    fn the_pictures_take_turns_on_either_side_of_the_sentence() {
        let rests = Rests {
            before: 2,
            is_shadowed: true,
            after: 2,
        };
        assert_eq!(rests.around(SPEECH).before, PICTURE_REST * 2);
        let at = |seconds| rests.picture_at(Duration::from_secs(seconds), SPEECH);
        assert_eq!([at(0), at(2)], [Some(Shown::Before(0)); 2]);
        assert_eq!([at(3), at(5)], [Some(Shown::Before(1)); 2]);
        assert_eq!([at(6), at(9)], [None, None]);
        assert_eq!([at(10), at(12)], [Some(Shown::After(0)); 2]);
        assert_eq!([at(13), at(16), at(17)], [Some(Shown::After(1)); 3]);

        let none = Rests::default().picture_at(SPEECH * 2, SPEECH);
        assert_eq!(none, None);
    }
}
