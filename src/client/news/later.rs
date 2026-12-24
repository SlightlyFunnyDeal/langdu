//! The articles a reader saved to read later: each page's address, when it
//! was saved, and its headline, newest first, one to a line - the headline
//! kept because the feed it came from forgets it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use rust_i18n::t;

use super::one_line;
use crate::client::files::{read_bytes, write_bytes};

/// What separates a line's address, time and headline.
const SEPARATOR: char = '\t';

/// One article saved to read later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The page it was read from, which its kept copy is found by.
    pub url: String,
    /// When it was saved.
    #[expect(
        clippy::struct_field_names,
        reason = "a saved word's time is `saved_at` too; one name for one idea"
    )]
    pub saved_at: Timestamp,
    /// Its headline.
    pub title: String,
}

/// The articles saved to read later, newest first.
#[derive(Debug, Clone, Default)]
pub struct Later {
    file: Option<PathBuf>,
    items: Vec<Saved>,
}

impl Later {
    /// What the file at `path` lists; a missing or unreadable file lists
    /// nothing, and a line that does not read is passed over.
    #[must_use]
    pub fn read(path: &Path) -> Self {
        let text = read_bytes(path)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        Self {
            file: Some(path.to_owned()),
            items: text.lines().filter_map(parsed).collect(),
        }
    }

    /// Every article saved, newest first.
    #[must_use]
    pub fn items(&self) -> &[Saved] {
        &self.items
    }

    /// Whether the page at `url` is saved.
    #[must_use]
    pub fn holds(&self, url: &str) -> bool {
        self.items.iter().any(|saved| saved.url == url)
    }

    /// Saves the page at `url`, headed `title`, first in the list, moving it
    /// there if it was already saved.
    ///
    /// # Errors
    ///
    /// The file could not be written; the article is saved for the session
    /// all the same.
    pub fn save(&mut self, url: &str, title: &str, now: Timestamp) -> Result<(), String> {
        self.items.retain(|saved| saved.url != url);
        let saved = Saved {
            url: one_line(url),
            saved_at: now,
            title: one_line(title),
        };
        self.items.insert(0, saved);
        self.write_all()
    }

    /// Takes the page at `url` off the list.
    ///
    /// # Errors
    ///
    /// The file could not be written; the article is off the list for the
    /// session all the same.
    pub fn remove(&mut self, url: &str) -> Result<(), String> {
        self.items.retain(|saved| saved.url != url);
        self.write_all()
    }

    fn write_all(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let text = self.items.iter().fold(String::new(), |mut text, saved| {
            let _ = writeln!(
                text,
                "{}{SEPARATOR}{}{SEPARATOR}{}",
                saved.url,
                saved.saved_at.as_second(),
                saved.title
            );
            text
        });
        if write_bytes(file, text.as_bytes()) {
            Ok(())
        } else {
            Err(t!("later.unwritten", path = file.display()).into_owned())
        }
    }
}

/// The article a line of the file names, if the line reads.
fn parsed(line: &str) -> Option<Saved> {
    let mut parts = line.splitn(3, SEPARATOR);
    let url = parts.next().filter(|url| !url.is_empty())?;
    let saved_at = Timestamp::from_second(parts.next()?.parse().ok()?).ok()?;
    Some(Saved {
        url: url.to_owned(),
        saved_at,
        title: parts.next()?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::Later;
    use crate::client::fixtures::temp_dir;

    const FIRST: &str = "https://news.example/a";
    const SECOND: &str = "https://news.example/b";

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).expect("a time")
    }

    fn urls(later: &Later) -> Vec<&str> {
        later
            .items()
            .iter()
            .map(|saved| saved.url.as_str())
            .collect()
    }

    /// What is saved is read back newest first, and saving one again moves
    /// it to the top rather than listing it twice.
    #[test]
    fn saved_articles_read_back_newest_first() {
        let path = temp_dir("later-save").join("news/later");
        let mut later = Later::read(&path);
        later.save(FIRST, "颱風\t來襲", at(1)).expect("written");
        later.save(SECOND, "股市大漲", at(2)).expect("written");
        later.save(FIRST, "颱風來襲", at(3)).expect("written");

        let again = Later::read(&path);

        assert_eq!(urls(&again), [FIRST, SECOND]);
        assert_eq!(again.items()[0].title, "颱風來襲");
        assert_eq!(again.items()[0].saved_at, at(3));
        assert!(again.holds(SECOND));
    }

    /// An article taken off is gone from the file too.
    #[test]
    fn a_removed_article_is_gone_from_the_file() {
        let path = temp_dir("later-remove").join("later");
        let mut later = Later::read(&path);
        later.save(FIRST, "一", at(1)).expect("written");
        later.save(SECOND, "二", at(2)).expect("written");

        later.remove(SECOND).expect("written");

        assert_eq!(urls(&Later::read(&path)), [FIRST]);
    }

    /// A missing file lists nothing, and a line that does not read is
    /// passed over rather than losing the rest.
    #[test]
    fn a_missing_file_or_a_broken_line_lists_what_reads() {
        let dir = temp_dir("later-broken");
        assert_eq!(Later::read(&dir.join("none")).items(), []);
        let path = dir.join("later");
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(
            &path,
            format!("{FIRST}\t1\t一\nbroken line\n\tx\t二\n{SECOND}\t2\t二\n"),
        )
        .expect("written");

        assert_eq!(urls(&Later::read(&path)), [FIRST, SECOND]);
    }
}
