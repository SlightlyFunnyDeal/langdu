//! The articles saved to read later, as the session holds them: the list,
//! and each article's sentences, which how much of its voice is ready is
//! counted over.

mod preparing;

use std::collections::{HashMap, HashSet};

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Local, Res, ResMut, Resource};
use jiff::Timestamp;

use crate::client::news::{Later, Saved};
use crate::client::open::page_named;
use crate::client::queue::job::sentences_of;

use crate::reader::Book;

use super::reach::NewsReach;
use super::state::News;
use crate::ui::book::kept::Copies;
use crate::ui::book::opened::Opened;
use crate::ui::book::position::Bookmarks;
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::voice::cache::ClipCache;
pub use preparing::Preparing;

/// The articles saved to read later, and the sentences of each one whose
/// copy was read.
#[derive(Resource, Debug, Default)]
pub struct ReadLater {
    list: Later,
    sentences: HashMap<String, Vec<String>>,
}

impl ReadLater {
    /// Every article saved, newest first.
    pub fn items(&self) -> &[Saved] {
        self.list.items()
    }

    /// Whether the page at `url` is saved.
    pub fn holds(&self, url: &str) -> bool {
        self.list.holds(url)
    }

    /// How many of the sentences of the article saved from `url` are spoken
    /// or given up on by its job in `jobs`, of how many, where its copy was
    /// read.
    pub fn progress(&self, url: &str, clips: &ClipCache, jobs: &Jobs) -> Option<(usize, usize)> {
        let sentences = self.sentences.get(url)?;
        let job = jobs.saved(url, JobKind::Speak);
        let settled = sentences
            .iter()
            .filter(|sentence| {
                clips.holds(sentence) || job.is_some_and(|job| job.gave_up_on(sentence))
            })
            .count();
        Some((settled, sentences.len()))
    }

    /// Saves `book`, read from `url`, first in the list, and prepares it.
    ///
    /// # Errors
    ///
    /// The list could not be written; the article is saved and prepared for
    /// the session all the same.
    pub fn save(
        &mut self,
        url: &str,
        book: &Book,
        preparing: &mut Preparing,
        now: Timestamp,
    ) -> Result<(), String> {
        self.track(url, book, preparing);
        self.list.save(url, &book.title, now)
    }

    /// Holds the sentences of `book`, read from `url`, and queues what they
    /// are short of.
    fn track(&mut self, url: &str, book: &Book, preparing: &mut Preparing) {
        if !preparing.is_of_use() {
            return;
        }
        let cut = sentences_in(book);
        preparing.prepare(url, &book.title, &cut);
        self.sentences.insert(url.to_owned(), cut);
    }

    /// Prepares the article saved from `url` again, out of the sentences
    /// held for it, answering with the first of what was queued and its
    /// headline - or with nothing, where it is short of nothing that has no
    /// job, or none are held.
    pub fn prepare_again(&self, url: &str, preparing: &mut Preparing) -> Option<(JobKind, &str)> {
        let saved = self.items().iter().find(|saved| saved.url == url)?;
        let sentences = self.sentences.get(url)?;
        let queued = preparing.prepare(url, &saved.title, sentences)?;
        Some((queued, &saved.title))
    }

    /// Takes the page at `url` off the list, and its work off `jobs`.
    ///
    /// # Errors
    ///
    /// The list could not be written; the article is off it for the
    /// session all the same.
    pub fn remove(&mut self, url: &str, jobs: &mut Jobs) -> Result<(), String> {
        self.sentences.remove(url);
        jobs.cancel_saved(url);
        self.list.remove(url)
    }
}

/// The sentences of an article read as `book`, which is its one chapter.
fn sentences_in(book: &Book) -> Vec<String> {
    (book.chapters.first()).map_or_else(Vec::new, |chapter| sentences_of(&chapter.text))
}

/// Reads the list at start-up, and each saved article's copy, and prepares
/// the newest of those that are short of something, as many as are worked at
/// once: the list, not the jobs, is what remembers what still wants a voice
/// from one session to the next.
pub fn load_later(
    reach: Res<NewsReach>,
    copies: Res<Copies>,
    mut later: ResMut<ReadLater>,
    mut preparing: Preparing,
) {
    let Some(file) = &reach.later else {
        return;
    };
    let ReadLater { list, sentences } = &mut *later;
    *list = Later::read(file);
    if !preparing.is_of_use() {
        return;
    }
    for saved in list.items() {
        let Some(Ok(book)) = copies.open(&saved.url) else {
            continue;
        };
        let cut = sentences_in(&book);
        if preparing.has_room_for(&saved.url) {
            preparing.prepare(&saved.url, &book.title, &cut);
        }
        sentences.insert(saved.url.clone(), cut);
    }
}

/// Holds a saved article's sentences anew, and prepares it again, when it
/// opens with another text than the one held: its page was fetched again, or
/// for the first time since its copy went. One opened as it was is left
/// alone, with a job the reader cancelled still cancelled.
pub fn track_opened(
    opened: Res<Opened>,
    bookmarks: Res<Bookmarks>,
    mut later: ResMut<ReadLater>,
    mut preparing: Preparing,
) {
    if !opened.is_changed() {
        return;
    }
    let Some(url) = bookmarks.origin().and_then(page_named) else {
        return;
    };
    // Asked before either is taken, which marks it changed.
    if !later.holds(url) || later.sentences.get(url) == Some(&sentences_in(opened.book())) {
        return;
    }
    preparing.jobs.cancel_saved(url);
    later.track(url, opened.book(), &mut preparing);
}

/// Puts what a saved article was prepared with back to work when clips or
/// English of it go, whichever way they went, as far down the list as
/// articles are worked unasked. An article with no job that was not wholly
/// prepared is one whose job the reader cancelled, or that there was no room
/// for, and is left.
pub fn renew_saved(
    later: Res<ReadLater>,
    mut preparing: Preparing,
    mut whole: Local<[HashSet<String>; JobKind::ALL.len()]>,
) {
    for (kind, whole) in JobKind::ALL.into_iter().zip(whole.iter_mut()) {
        // The list as well: a text replaced is no longer the one that was whole.
        if !preparing.kept.has_changed(kind) && !later.is_changed() {
            continue;
        }
        let mut now_whole = HashSet::new();
        for saved in later.items() {
            let Some(sentences) = later.sentences.get(&saved.url) else {
                continue;
            };
            if preparing.is_whole(kind, sentences) {
                now_whole.insert(saved.url.clone());
            } else {
                preparing.renew(saved, kind, sentences, whole.contains(&saved.url));
            }
        }
        *whole = now_whole;
    }
}

/// Leaves a saved article's feed items out of the list, which leads with it.
pub fn hide_saved(later: Res<ReadLater>, mut news: ResMut<News>) {
    if later.is_changed() {
        let saved = later.items().iter().map(|saved| saved.url.clone());
        news.hide(saved.collect());
    }
}

#[cfg(test)]
mod tests;
