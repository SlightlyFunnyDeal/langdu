//! The saved words, laid over the page: each with how it is read and a
//! line of what it means, newest first, the sentence it was saved from
//! under the list.
//!
//! What a word means is asked of the dictionaries as the list is drawn,
//! since the list keeps only the word and where it was met.

use std::borrow::Cow;
use std::ops::Range;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::client::shelf::names;
use crate::common::command::{Args, Outcome, words};
use crate::common::saved::SavedWord;
use crate::reader::Reader;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Query, Ref, Res, ResMut, With, Without};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_widgets::block::Block;
use plurimus::ratatui_widgets::borders::Borders;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::ui::style::UiLabel;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::chrome::ago::ago;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{fixed, placed, rows};
use crate::ui::chrome::mouse::{Taps, run_clicked};
use crate::ui::chrome::overlay::{ListRows, ListTop, Pick, Standing, shared, spawn_pick_list};
use crate::ui::chrome::theme::Look;
use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::saved::Saved;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::text::{clipped_end, display_width, padded};

/// The rows under the list: a rule, the sentence, and where it was met.
const DETAIL_ROWS: f32 = 3.0;

/// The cells between a row's columns.
const GAP: &str = "  ";

/// What stands between where a word was met and when.
const DETAIL_SEPARATOR: &str = " · ";

/// The overlay's root; its box is the child.
#[derive(Component, Debug, Default)]
pub struct WordsRoot;

/// The box, whose title counts the words.
#[derive(Component, Debug)]
pub struct WordsBox;

/// The list of words, its pick the row in hand.
#[derive(Component, Debug)]
pub struct WordsList;

/// The lines under the list, about the row in hand.
#[derive(Component, Debug)]
pub struct WordsDetail;

/// Opens the list over whatever holds the keyboard.
pub fn open_words(
    _: In<Args>,
    mut commands: Commands,
    mut standing: Standing<WordsRoot>,
    saved: Res<Saved>,
) -> Outcome {
    let count = saved.words().saved().len();
    let Some(inside) = standing.open(&mut commands, title(count), shared()) else {
        return Outcome::Done;
    };
    commands.entity(inside).insert(WordsBox);
    let list = (
        WordsList,
        HoldsKeys(Holder::Words),
        TakesKeys,
        Pick::first_of(count),
    );
    spawn_pick_list(&mut commands, inside, list)
        .observe(run_clicked(words::WORD_OPEN.name, Taps::Any));
    commands.spawn((
        WordsDetail,
        UiWidget::default(),
        placed(),
        rows(DETAIL_ROWS),
        ChildOf(inside),
    ));
    Outcome::Done
}

fn title(count: usize) -> Cow<'static, str> {
    t!("words.title", count = count)
}

/// The word a row shows: the newest is the first row.
fn word_at(saved: &[SavedWord], row: usize) -> Option<&SavedWord> {
    saved.iter().rev().nth(row)
}

/// What the list and the lines under it are drawn from.
#[derive(SystemParam)]
pub struct Listed<'w> {
    saved: Res<'w, Saved>,
    reading: Res<'w, Reading>,
    preferences: Res<'w, Preferences>,
    look: Look<'w>,
}

impl Listed<'_> {
    fn is_changed(&self) -> bool {
        self.saved.is_changed() || self.preferences.is_changed() || self.look.is_changed()
    }

    /// The rows `in_view` of the list, newest first, their columns lined
    /// up and the one `picked` drawn as the pick.
    fn rows(&self, in_view: Range<usize>, picked: usize, width: u16) -> Vec<Line<'static>> {
        let order = names(&self.preferences.settings().dictionaries);
        let shown: Vec<Row> = self
            .saved
            .words()
            .saved()
            .iter()
            .rev()
            .skip(in_view.start)
            .take(in_view.len())
            .map(|word| Row::of(word, self.reading.reader(), &order))
            .collect();
        let word_cols = shown.iter().map(|row| display_width(row.word)).max();
        let reading_cols = shown.iter().map(|row| display_width(&row.reading)).max();
        let (word_cols, reading_cols) = (word_cols.unwrap_or(0), reading_cols.unwrap_or(0));
        let theme = self.look.theme();
        shown
            .iter()
            .enumerate()
            .map(|(at, row)| {
                let line = Line::raw(row.drawn(word_cols, reading_cols, width));
                if in_view.start + at == picked {
                    line.patch_style(theme.picked)
                } else {
                    line
                }
            })
            .collect()
    }
}

/// Keeps the list showing the words as they stand, and the lines under it
/// the sentence of the one in hand.
pub fn show_words(
    listed: Listed,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, &mut Pick), With<WordsList>>,
    mut details: Query<&mut UiWidget, (With<WordsDetail>, Without<WordsList>)>,
    mut boxes: Query<&mut UiLabel, With<WordsBox>>,
) {
    let Ok((mut widget, area, mut top, mut pick)) = lists.single_mut() else {
        return;
    };
    if !listed.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let saved = listed.saved.words().saved();
    let over = pick.over(saved.len());
    pick.set_if_neq(over);
    let area = fixed(*area);
    let height = usize::from(area.height);
    top.set_if_neq(top.showing(pick.at(), height));
    let lines = listed.rows(top.in_view(height, saved.len()), pick.at(), area.width);
    *widget = ListRows::widget(lines, Line::raw(t!("words.none")));
    if let Ok(mut detail) = details.single_mut() {
        *detail = detail_of(word_at(saved, pick.at()), area.width);
    }
    if listed.saved.is_changed() {
        for mut label in &mut boxes {
            label.0 = Line::raw(title(saved.len()));
        }
    }
}

/// One row: the word, how it is read, and the first line of what the
/// dictionary a card offers first for it says.
struct Row<'a> {
    word: &'a str,
    reading: String,
    gloss: String,
}

impl<'a> Row<'a> {
    fn of(word: &'a SavedWord, reader: &Reader, order: &[&str]) -> Self {
        let found = reader.look_up(&word.word, order);
        let entry = found.first().and_then(|found| found.entries.first());
        let gloss = entry.and_then(|entry| entry.lines().next());
        Self {
            word: &word.word,
            reading: reader.reading(&word.word, order).unwrap_or_default(),
            gloss: gloss.map(|line| line.text()).unwrap_or_default(),
        }
    }

    /// The row with its word and reading padded out so the columns line
    /// up, cut to the list's `width`.
    fn drawn(&self, word_cols: u16, reading_cols: u16, width: u16) -> String {
        let row = format!(
            "{}{GAP}{}{GAP}{}",
            padded(self.word, word_cols),
            padded(&self.reading, reading_cols),
            self.gloss
        );
        clipped_end(row.trim_end(), width)
    }
}

/// The lines under the list: the sentence `word` was saved from, and the
/// book, the chapter and how long ago.
fn detail_of(word: Option<&SavedWord>, width: u16) -> UiWidget {
    let lines = word.map_or_else(Vec::new, |word| {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_secs().saturating_sub(word.saved_at));
        let (source, ago) = (word.source(), ago(Duration::from_secs(since)));
        let met = if source.is_empty() {
            ago.into_owned()
        } else {
            format!("{source}{DETAIL_SEPARATOR}{ago}")
        };
        vec![
            Line::raw(clipped_end(&word.sentence, width)),
            Line::raw(clipped_end(&met, width)),
        ]
    });
    UiWidget::new(Paragraph::new(lines).block(Block::new().borders(Borders::TOP)))
}

/// Takes the word in hand off the list. Nothing is asked first: `s` on
/// the page saves it again.
pub fn remove_word(
    _: In<Args>,
    mut saved: ResMut<Saved>,
    mut toasts: ResMut<Toasts>,
    lists: Query<&Pick, With<WordsList>>,
) -> Outcome {
    let Some(pick) = lists.iter().next() else {
        return Outcome::Done;
    };
    let Some(word) = word_at(saved.words().saved(), pick.at()) else {
        return Outcome::Done;
    };
    let word = word.word.clone();
    match saved.remove(&word) {
        Ok(()) => toasts.say(t!("words.unsaved", word = word)),
        Err(why) => toasts.warn(why),
    }
    Outcome::Done
}

mod export;
mod opening;

pub use export::export_words;
pub use opening::{land_on_word, open_word};

#[cfg(test)]
mod tests;
