//! What is kept of the news between sessions: each feed's last body, so
//! the list stands before a fetch lands and without a network, and which
//! items the reader has opened.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::common::naming::{fingerprint, named};
use jiff::{SignedDuration, Timestamp};

use super::one_line;
use crate::client::files::{read_bytes, write_bytes};

/// What a feed's body is kept as, beside its name.
const BODY_EXTENSION: &str = "feed";

/// How long an opened item is remembered as opened.
const SEEN_FOR: SignedDuration = SignedDuration::from_hours(30 * 24);

/// What separates an item's id from when it was opened, on its line.
const SEPARATOR: char = '\t';

/// Each feed's last body, one file to a feed, named by its address.
#[derive(Debug, Clone)]
pub struct Bodies {
    dir: PathBuf,
}

impl Bodies {
    /// The bodies kept under `dir`.
    #[must_use]
    pub const fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path_of(&self, url: &str) -> PathBuf {
        let name = named(fingerprint(&[url.as_bytes()]));
        self.dir.join(name).with_extension(BODY_EXTENSION)
    }

    /// The last body kept for the feed at `url`, if one was.
    #[must_use]
    pub fn read(&self, url: &str) -> Option<Vec<u8>> {
        read_bytes(&self.path_of(url))
    }

    /// When a body was last kept for the feed at `url`, if one was: its
    /// file is replaced each time, even by a body that reads the same.
    #[must_use]
    pub fn kept_at(&self, url: &str) -> Option<SystemTime> {
        fs::metadata(self.path_of(url)).ok()?.modified().ok()
    }

    /// Keeps `body` as the feed at `url`'s last, answering whether it was:
    /// beside its name and moved onto it, as a clip is, so a write cut
    /// short leaves the last whole one.
    #[must_use]
    pub fn keep(&self, url: &str, body: &[u8]) -> bool {
        write_bytes(&self.path_of(url), body)
    }
}

/// The items opened in the last thirty days, by id, with when each was.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    file: Option<PathBuf>,
    opened: HashMap<String, Timestamp>,
}

impl Seen {
    /// What the file at `path` remembers at `now`, less what has lapsed,
    /// which is written out of it again; a missing or unreadable file
    /// remembers nothing.
    #[must_use]
    pub fn read(path: &Path, now: Timestamp) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let mut lines = 0;
        let opened: HashMap<String, Timestamp> = text
            .lines()
            .inspect(|_| lines += 1)
            .filter_map(|line| {
                let (id, at) = line.rsplit_once(SEPARATOR)?;
                let at = Timestamp::from_second(at.parse().ok()?).ok()?;
                (now - at < SEEN_FOR).then(|| (id.to_owned(), at))
            })
            .collect();
        let seen = Self {
            file: Some(path.to_owned()),
            opened,
        };
        if seen.opened.len() < lines {
            // Best effort: a list that could not be shortened is read again
            // and shortened then.
            let _ = seen.write_all();
        }
        seen
    }

    /// Whether the item `id`, as an item carries it, was opened.
    #[must_use]
    pub fn is_seen(&self, id: &str) -> bool {
        self.opened.contains_key(id)
    }

    /// Remembers the item `id` as opened at `now`.
    ///
    /// # Errors
    ///
    /// The file could not be written; the item is remembered for the
    /// session all the same.
    pub fn mark(&mut self, id: &str, now: Timestamp) -> Result<(), String> {
        let id = one_line(id);
        if self.opened.insert(id.clone(), now).is_some() {
            return Ok(());
        }
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        }
        let mut appended = OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .map_err(|error| error.to_string())?;
        writeln!(appended, "{id}{SEPARATOR}{}", now.as_second()).map_err(|error| error.to_string())
    }

    fn write_all(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let text = self
            .opened
            .iter()
            .fold(String::new(), |mut text, (id, at)| {
                let _ = writeln!(text, "{id}{SEPARATOR}{}", at.as_second());
                text
            });
        fs::write(file, text).map_err(|error| error.to_string())
    }
}
