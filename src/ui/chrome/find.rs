//! Finding a line in the open book: what is typed, over every sentence that
//! holds it, each with the chapter it is in; one picked is gone to. It opens
//! on the word in focus, so its other sentences are there to see at once.

use std::ops::Range;

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{
    Commands, Component, Message, MessageReader, MessageWriter, Query, Ref, Res, With,
};
use bevy_ecs::system::In;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::text::TextInput;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::common::command::{Args, Outcome, book};
use crate::common::words::is_word;
use crate::dictionary::fold;
use crate::reader::split_sentences;
use crate::ui::book::library::Library;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::form::placeholder;
use crate::ui::chrome::keys::{Holder, HoldsKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::{Taps, run_clicked};
use crate::ui::chrome::overlay::{
    GAP, ListRows, ListTop, Pick, Standing, rows_in_view, shared, spawn_input_list,
};
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::reading::navigate::Focused;
use crate::ui::text::{clipped_end, clipped_start, display_width, padded};
use crate::ui::voice::transport::Transport;

/// The most cells a chapter's title takes at the right of a row.
const CHAPTER_COLS: u16 = 16;

/// The overlay's root; the line and the list are its children.
#[derive(Component, Debug, Default)]
pub struct FindRoot;

/// The line typed into, over the list.
#[derive(Component, Debug)]
pub struct FindInput;

/// Asks to go to the row in hand, once the list is what was typed.
#[derive(Message, Debug, Clone, Copy)]
pub struct GoToHit;

/// A sentence that holds what is looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    chapter: usize,
    /// The sentence, in the chapter's text.
    sentence: Range<usize>,
    /// The first match in it, in the chapter's text, as far as the sentence
    /// goes.
    at: Range<usize>,
}

/// What the list shows, kept on it: the book's chapters as they are matched,
/// the line looked for, and the sentences that hold it.
#[derive(Component, Debug, Default)]
pub struct Finding {
    chapters: Vec<String>,
    line: String,
    hits: Vec<Hit>,
}

/// Opens the search over the page, on the word in focus: selected, so that
/// typing takes its place.
pub fn open_find(
    _: In<Args>,
    focused: Focused,
    mut standing: Standing<FindRoot>,
    mut commands: Commands,
) -> Outcome {
    let Some(inside) = standing.open(&mut commands, t!("find.title"), shared()) else {
        return Outcome::Done;
    };
    let parts = (
        (
            FindInput,
            HoldsKeys(Holder::Find),
            placeholder(&t!("find.hint")),
        ),
        (Finding::default(), Pick::default()),
    );
    let (field, list) = spawn_input_list(&mut commands, inside, parts);
    let mut typed = TextInput::new(focused.word().unwrap_or_default());
    typed.select_all();
    commands.entity(field).insert(typed);
    commands
        .entity(list)
        .observe(run_clicked(book::FIND_GO.name, Taps::Any));
    Outcome::Done
}

/// Lists what holds the line as it is typed, the pick on the first past the
/// sentence in hand, and again as the book changes under it, whose places
/// would be another text's.
pub fn track_find(
    inputs: Query<&TextInput, With<FindInput>>,
    mut lists: Query<(&mut Finding, &mut Pick)>,
    opened: Res<Opened>,
    (focused, transport): (Focused, Res<Transport>),
) {
    let (Ok(typed), Ok((mut finding, mut pick))) = (inputs.single(), lists.single_mut()) else {
        return;
    };
    let is_stale = finding.is_added() || opened.is_changed();
    let is_typed = finding.line != typed.value();
    if !is_stale && !is_typed {
        return;
    }
    if is_stale {
        let chapters = &opened.book().chapters;
        finding.chapters = chapters
            .iter()
            .map(|chapter| matchable(&chapter.text))
            .collect();
    }
    typed.value().clone_into(&mut finding.line);
    finding.hits = hits(&finding.chapters, &opened, &finding.line);
    let count = finding.hits.len();
    let picked = if is_typed {
        let read = transport
            .sentence_in_hand(&focused)
            .and_then(|at| focused.reading().sentence_span(at));
        let place = (opened.index(), read.map_or(0, |sentence| sentence.end));
        let onward = (finding.hits).partition_point(|hit| (hit.chapter, hit.at.start) < place);
        Pick::first_of(count).picking(onward)
    } else {
        pick.over(count)
    };
    pick.set_if_neq(picked);
}

/// A text as it is matched: in one script and one case, each character still
/// one character.
fn matchable(text: &str) -> String {
    let mut folded = fold(text);
    folded.make_ascii_lowercase();
    folded
}

/// The sentences of the book that hold `line`, in reading order; none for a
/// line with no word in it, which a focus could not land on. `chapters` are
/// the book's, each made [`matchable`].
fn hits(chapters: &[String], opened: &Opened, line: &str) -> Vec<Hit> {
    let wanted = matchable(line.trim());
    if !is_word(&wanted) {
        return Vec::new();
    }
    chapters
        .iter()
        .enumerate()
        .flat_map(|(chapter, folded)| {
            let text = opened.chapter_text(chapter).unwrap_or_default();
            hits_in(chapter, text, folded, &wanted)
        })
        .collect()
}

/// The sentences of `text`, the chapter at `chapter`, that hold `wanted`,
/// found in `folded`, which is `text` made [`matchable`].
fn hits_in(chapter: usize, text: &str, folded: &str, wanted: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    if !folded.contains(wanted) {
        return hits;
    }
    let characters = wanted.chars().count();
    let sentences = split_sentences(text);
    // A folded character may be longer or shorter than the one it stands for,
    // so a match is placed in the text by counting characters, not bytes.
    let mut places = folded.char_indices().zip(text.char_indices());
    for (matched, _) in folded.match_indices(wanted) {
        let Some((_, (start, _))) = places.find(|((at, _), _)| *at == matched) else {
            break;
        };
        if hits.last().is_some_and(|hit| start < hit.sentence.end) {
            continue;
        }
        let holding = sentences.partition_point(|sentence| sentence.end <= start);
        let Some(sentence) = sentences.get(holding).cloned() else {
            break;
        };
        let held = text[start..sentence.end].chars().take(characters);
        let at = start..start + held.map(char::len_utf8).sum::<usize>();
        hits.push(Hit {
            chapter,
            sentence,
            at,
        });
    }
    hits
}

/// Asks to go to the row in hand, for [`settle_find`] to go to.
///
/// Not gone to here: a key runs its command before what was typed with it in
/// one burst has reached the line, let alone the list.
pub fn go_to_hit(_: In<Args>, mut asked: MessageWriter<GoToHit>) -> Outcome {
    asked.write(GoToHit);
    Outcome::Done
}

/// Goes to the row in hand once asked, and puts the search away; where
/// nothing is listed, it stays.
pub fn settle_find(
    mut asked: MessageReader<GoToHit>,
    lists: Query<(&Finding, &Pick)>,
    mut library: Library,
    mut standing: Standing<FindRoot>,
    mut commands: Commands,
) {
    if asked.read().count() == 0 {
        return;
    }
    if let Ok((finding, pick)) = lists.single()
        && let Some(hit) = finding.hits.get(pick.at())
    {
        library.open_place(hit.chapter, hit.at.start);
        standing.close(&mut commands);
    }
}

/// Keeps the list showing what was found, building only the rows in view.
pub fn show_find(
    opened: Res<Opened>,
    look: Look,
    mut lists: Query<(
        &mut UiWidget,
        Ref<Finding>,
        Ref<UiArea>,
        &mut ListTop,
        Ref<Pick>,
    )>,
) {
    let Ok((mut widget, finding, area, mut top, pick)) = lists.single_mut() else {
        return;
    };
    if !finding.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let area = fixed(*area);
    let theme = look.theme();
    let lines = rows_in_view(&mut top, *pick, area.height, theme.picked, |at| {
        row(&finding.hits[at], &opened, area.width, &theme)
    });
    let nothing = if is_word(&finding.line) {
        Line::styled(t!("find.nothing-matches"), theme.doc)
    } else {
        Line::default()
    };
    *widget = ListRows::widget(lines, nothing);
}

/// A row: the sentence cut to its room around the match, and at the right
/// the chapter it is in, where the book has more than one.
fn row(hit: &Hit, opened: &Opened, width: u16, theme: &Theme) -> Line<'static> {
    let chapter = if opened.count() > 1 {
        let title = clipped_end(&opened.chapter_title(hit.chapter), CHAPTER_COLS);
        format!("{GAP}{title}")
    } else {
        String::new()
    };
    let room = width.saturating_sub(display_width(&chapter));
    let text = opened.chapter_text(hit.chapter).unwrap_or_default();
    let [before, matched, after] = around(text, hit, room);
    let taken = display_width(&before) + display_width(&matched);
    Line::from(vec![
        Span::raw(before),
        Span::styled(matched, theme.focus),
        Span::raw(padded(&after, room.saturating_sub(taken))),
        Span::styled(chapter, theme.doc),
    ])
}

/// The hit's sentence in `width` cells, as what comes before the match, the
/// match, and what comes after: each side has half the room the match leaves,
/// and what the other does not need.
fn around(text: &str, hit: &Hit, width: u16) -> [String; 3] {
    let before = &text[hit.sentence.start..hit.at.start];
    let after = &text[hit.at.end..hit.sentence.end];
    let matched = clipped_end(&text[hit.at.clone()], width);
    let room = width - display_width(&matched);
    let after_cols = display_width(after).min(room - display_width(before).min(room / 2));
    let before = clipped_start(before, room - after_cols);
    let after = clipped_end(after, room - display_width(&before));
    [before, matched, after]
}

#[cfg(test)]
mod tests;
