//! The news's rows: the articles saved for later pinned first, each with
//! how much of its voice is ready, then every feed's items.

use std::borrow::Cow;

use crate::client::news::{Item, Saved};
use jiff::Timestamp;
use rust_i18n::t;

use super::SEPARATOR;
use super::later::ReadLater;
use super::state::{News, Source};
use crate::ui::chrome::ago::{DAY, HOUR, MINUTE};
use crate::ui::chrome::overlay::columns;
use crate::ui::queue::jobs::Jobs;
use crate::ui::voice::cache::ClipCache;

/// What marks an article saved for later.
const PINNED: &str = "★ ";

/// What marks an item not yet opened, and the room it takes on one that was.
const UNSEEN: &str = "● ";
const SEEN: &str = "  ";

/// What a row of the items shows.
pub(super) enum Row<'a> {
    /// An article saved for later.
    Saved(&'a Saved),
    /// A feed's item, and the feed.
    Item(&'a Source, &'a Item),
}

/// How many saved articles lead the items: all of them, unless the list is
/// narrowed to one source, which then shows that source alone.
pub(super) fn pinned(news: &News, later: &ReadLater) -> usize {
    if news.filter().is_some() {
        0
    } else {
        later.items().len()
    }
}

/// How many rows the items show.
pub(super) fn rows_len(news: &News, later: &ReadLater) -> usize {
    pinned(news, later) + news.shown_len()
}

/// What the row at `at` of the items shows.
pub(super) fn row_at<'a>(news: &'a News, later: &'a ReadLater, at: usize) -> Option<Row<'a>> {
    let pinned = pinned(news, later);
    if at < pinned {
        return later.items().get(at).map(Row::Saved);
    }
    let (source, item) = news.shown(at - pinned)?;
    Some(Row::Item(source, item))
}

/// What the news's rows are drawn from.
pub(super) struct Drawn<'a> {
    /// The news.
    pub news: &'a News,
    /// The articles saved for later.
    pub later: &'a ReadLater,
    /// What has been spoken, which a saved article's readiness is.
    pub clips: &'a ClipCache,
    /// The jobs voicing them, which know what the voice gave up on.
    pub jobs: &'a Jobs,
    /// The time an item's age is counted to.
    pub now: Timestamp,
    /// The cells a row has.
    pub width: u16,
}

impl Drawn<'_> {
    /// The row at `at`, and whether it is drawn quieter.
    pub(super) fn line(&self, at: usize) -> (String, bool) {
        match row_at(self.news, self.later, at) {
            Some(Row::Saved(saved)) => {
                let progress = self.later.progress(&saved.url, self.clips, self.jobs);
                (saved_row(saved, progress, self.width), false)
            }
            Some(Row::Item(source, item)) => {
                let is_seen = self.news.is_seen(&item.id);
                let row = item_row(item, &source.feed.name, is_seen, self.now, self.width);
                (row, is_seen)
            }
            None => (String::new(), false),
        }
    }
}

/// A saved article's row: its headline cut to fit, and at the right how
/// much of its voice is ready.
fn saved_row(saved: &Saved, progress: Option<(usize, usize)>, width: u16) -> String {
    let right = progress.map_or(Cow::Borrowed(""), readiness);
    columns(PINNED, &saved.title, &right, width)
}

/// How much of a voice is ready: all it will have, or how much in
/// hundredths.
fn readiness((settled, of): (usize, usize)) -> Cow<'static, str> {
    if settled >= of {
        t!("later.ready")
    } else {
        t!("later.progress", percent = settled * 100 / of)
    }
}

/// One item's row: whether it was opened, its headline cut to fit, and at
/// the right where it came from and how long ago.
fn item_row(item: &Item, source: &str, is_seen: bool, now: Timestamp, width: u16) -> String {
    let mark = if is_seen { SEEN } else { UNSEEN };
    let since = item
        .published
        .map(|at| u64::try_from((now - at).as_secs()).unwrap_or(0));
    let right = match since {
        Some(since) => format!("{source}{SEPARATOR}{}", age(since)),
        None => source.to_owned(),
    };
    columns(mark, &item.title, &right, width)
}

/// How old an item is, as briefly as a row has room for: `12m`, `5h`, `3d`.
fn age(seconds: u64) -> Cow<'static, str> {
    match seconds {
        0..MINUTE => t!("news.age.now"),
        MINUTE..HOUR => t!("news.age.minutes", count = seconds / MINUTE),
        HOUR..DAY => t!("news.age.hours", count = seconds / HOUR),
        _ => t!("news.age.days", count = seconds / DAY),
    }
}
