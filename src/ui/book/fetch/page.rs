//! A page fetched on a thread of its own, which keeps it, until the thread
//! is heard from or its row on the jobs is cancelled - what opening a page
//! and saving one for later both wait on.

use crate::client::article::Web;
use crate::client::kept::Kept;
use crate::client::news::Item;
use crate::client::open::fetch_kept;
use crate::common::text::as_book;
use crate::reader::Book;
use rust_i18n::t;

use super::interrupted;
use crate::ui::book::kept::Copies;
use crate::ui::queue::tasks::{Answer, Heard, TaskId, TaskKind, TaskStatus, Tasks};

/// What to read in place of a page that cannot be read: the text a feed
/// carried for it, which the fetch of that page carries with it.
#[derive(Debug, Clone)]
pub struct Fallback {
    /// Its headline.
    pub title: String,
    /// Its text.
    pub text: String,
}

impl Fallback {
    /// What `item` carried of its page, if it carried any text.
    pub fn of(item: &Item) -> Option<Self> {
        let text = item.text.clone()?;
        Some(Self {
            title: item.title.clone(),
            text,
        })
    }
}

/// A page being fetched, and listed on the jobs while it is.
pub struct PageFetch {
    /// The page.
    pub url: String,
    answer: Answer<Result<Book, String>>,
    fallback: Option<Fallback>,
}

impl PageFetch {
    /// Starts a thread fetching the page at `url` through `web`, keeping it
    /// under `kept`, and lists it in `tasks`.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn start(
        url: String,
        fallback: Option<Fallback>,
        kept: Option<Kept>,
        web: Web,
        tasks: &mut Tasks,
    ) -> Result<Self, String> {
        let task = tasks.start(TaskKind::Fetch { url: url.clone() });
        let fetched_from = url.clone();
        let spawned = Answer::spawn_async("langdu-fetch", task, async move {
            let fetched = fetch_kept(&web, &fetched_from, kept.as_ref()).await;
            tracing::info!(
                url = fetched_from,
                is_opened = fetched.is_ok(),
                "a page was fetched"
            );
            fetched
        });
        let Ok(answer) = spawned else {
            tasks.end(task, TaskStatus::Failed);
            return Err(t!("fetch.no-thread").into_owned());
        };
        Ok(Self {
            url,
            answer,
            fallback,
        })
    }

    /// Its row on the jobs.
    #[must_use]
    pub const fn task(&self) -> TaskId {
        self.answer.task()
    }

    /// What its thread has come to, its task's state read in `tasks`.
    pub fn heard(&self, tasks: &Tasks) -> Heard<Result<Book, String>> {
        self.answer.heard(tasks)
    }

    /// The page read from what its feed carried, which is kept in its place
    /// under `copies`, and why the page itself was not read; or, with
    /// nothing to fall back on, why not.
    pub fn fed(
        &self,
        copies: &Copies,
        why: Option<String>,
    ) -> Result<(Book, String), Option<String>> {
        let Some(fallback) = &self.fallback else {
            return Err(why);
        };
        copies.keep_text(&self.url, &fallback.title, &fallback.text);
        let book = as_book(fallback.title.clone(), fallback.text.clone());
        Ok((book, why.unwrap_or_else(interrupted)))
    }

    /// A fetch of `url` standing in flight and listed in `tasks`, answered
    /// by whatever the returned end sends, which is what the thread would
    /// have done.
    #[cfg(test)]
    pub fn standing(
        url: &str,
        tasks: &mut Tasks,
    ) -> (Self, std::sync::mpsc::Sender<Result<Book, String>>) {
        let task = tasks.start(TaskKind::Fetch {
            url: url.to_owned(),
        });
        let (answer, says) = Answer::standing(task);
        let fetch = Self {
            url: url.to_owned(),
            answer,
            fallback: None,
        };
        (fetch, says)
    }

    /// The same fetch, reading `fallback` should the page not be readable.
    #[cfg(test)]
    pub fn with_fallback(self, fallback: Fallback) -> Self {
        Self {
            fallback: Some(fallback),
            ..self
        }
    }
}
