//! The file itself: each key read on its own, and one written back at a
//! time through `toml_edit`, which keeps what it does not touch.

mod write;

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::dictionary::CEDICT;
use toml_edit::{DocumentMut, Item, Table};

use super::{
    CardReading, FaceName, Language, Settings, Speed, ThemeName, Unread, Zoom, unless_empty,
};
use crate::client::article::is_url;
use crate::client::files::read_text;
use crate::client::news::{Feed, default_feeds};
use crate::client::paths::in_data;

use crate::client::shelf::{Shelved, listed};
use crate::client::voice::VoiceKind;

pub use write::{write, write_feeds, write_shelf};

/// What the file is called in the config directory.
pub const CONFIG_FILE: &str = "config.toml";

/// The table the paths are kept under.
const PATHS: &str = "paths";

/// The table a command's keys are given under.
const KEYS: &str = "keys";

/// The tables the dictionaries are listed in, and their keys.
const DICTIONARIES: &str = "dictionaries";
const NAME: &str = "name";
const FILE: &str = "file";
const ENABLED: &str = "enabled";
const FETCHED: &str = "fetched";

/// The tables the followed feeds are listed in, and the key a feed is read
/// at; a feed's name is `NAME`, as a dictionary's is.
const FEEDS: &str = "feeds";
const URL: &str = "url";

/// Where each setting is kept: the tables it is under, then its name.
const LANGUAGE: &[&str] = &["language"];
const THEME: &[&str] = &["theme"];
const FACE: &[&str] = &["face"];
const VOICE: &[&str] = &["voice"];
const SPEAKER: &[&str] = &["speaker"];
const CPU: &[&str] = &["cpu"];
const AUTO_QUEUE: &[&str] = &["auto_queue"];
const AUTO_TRANSLATE: &[&str] = &["auto_translate"];
const TOUCH: &[&str] = &["touch"];
const PICTURES: &[&str] = &["pictures"];
const PICTURE_PAUSE: &[&str] = &["picture_pause"];
const TONES: &[&str] = &["tones"];
const PINYIN: &[&str] = &["pinyin"];
const CARD_READING: &[&str] = &["card_reading"];
const SPEED: &[&str] = &["speed"];
const ZOOM: &[&str] = &["zoom"];
const MODELS: &[&str] = &[PATHS, "models"];
const TRANSLATOR: &[&str] = &[PATHS, "translator"];
const DICTIONARY: &[&str] = &[PATHS, "dictionary"];
const RECORDINGS: &[&str] = &[PATHS, "recordings"];

/// The tables read whole.
const TABLES: &[&str] = &[PATHS, KEYS, DICTIONARIES, FEEDS];

/// The keys a row of the dictionaries is read at, and a row of the feeds.
const DICTIONARY_ROW: &[&str] = &[NAME, FILE, ENABLED, FETCHED];
const FEED_ROW: &[&str] = &[NAME, URL];

/// The settings the file at `path` holds, and what of it did not read. No
/// file is every default, and so is one that cannot be read or is not
/// TOML.
#[must_use]
pub fn read(path: &Path) -> (Settings, Vec<Unread>) {
    match read_text(path) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => (Settings::default(), Vec::new()),
        Err(error) => (Settings::default(), vec![Unread::File(error.to_string())]),
    }
}

/// The settings `text` holds, and what of it did not read.
pub(super) fn parse(text: &str) -> (Settings, Vec<Unread>) {
    let document = match text.parse::<DocumentMut>() {
        Ok(document) => document,
        Err(error) => return (Settings::default(), vec![Unread::Syntax(error.to_string())]),
    };
    let mut reading = Reading {
        document: &document,
        unread: Vec::new(),
        read: Vec::new(),
    };
    let defaults = Settings::default();
    let settings = Settings {
        language: reading.take(LANGUAGE, text_of(Language::named)),
        theme: reading.take(THEME, text_of(ThemeName::named)),
        face: reading.take(FACE, text_of(FaceName::named)),
        voice: reading.take_or(VOICE, text_of(VoiceKind::named), defaults.voice),
        speaker: reading.take(SPEAKER, text_of(|text| Some(unless_empty(text)))),
        cpu: reading.take(CPU, Item::as_bool),
        auto_queue: reading.take_or(AUTO_QUEUE, Item::as_bool, defaults.auto_queue),
        auto_translate: reading.take(AUTO_TRANSLATE, Item::as_bool),
        touch: reading.take(TOUCH, Item::as_bool),
        tones: reading.take(TONES, Item::as_bool),
        pinyin: reading.take(PINYIN, Item::as_bool),
        card_reading: reading.take(CARD_READING, text_of(CardReading::named)),
        pictures: reading.take_or(PICTURES, Item::as_bool, defaults.pictures),
        picture_pause: reading.take_or(PICTURE_PAUSE, Item::as_bool, defaults.picture_pause),
        speed: reading.take(SPEED, speed_of),
        zoom: reading.take(ZOOM, |item| item.as_integer().and_then(Zoom::of)),
        models: reading.take(MODELS, text_of(|text| Some(path_unless_empty(text)))),
        translator: reading.take_or(TRANSLATOR, path_of, defaults.translator),
        dictionary: reading.take(DICTIONARY, text_of(|text| Some(path_unless_empty(text)))),
        recordings: reading.take_or(RECORDINGS, path_of, defaults.recordings),
        dictionaries: listed(reading.dictionaries()),
        feeds: reading.feeds().unwrap_or_else(default_feeds),
        keys: reading.keys(),
    };
    reading.unknown();
    (settings, reading.unread)
}

/// The document as it is read, and what of it did not.
struct Reading<'a> {
    document: &'a DocumentMut,
    unread: Vec<Unread>,
    /// Every key a setting was read at, there or not.
    read: Vec<&'static [&'static str]>,
}

impl Reading<'_> {
    /// The value at `key`, read by `parse`; the type's default where the
    /// file sets nothing or something `parse` refuses, which is said.
    fn take<T: Default>(
        &mut self,
        key: &'static [&'static str],
        parse: impl Fn(&Item) -> Option<T>,
    ) -> T {
        self.take_or(key, parse, T::default())
    }

    /// The same, falling back to `default`.
    fn take_or<T>(
        &mut self,
        key: &'static [&'static str],
        parse: impl Fn(&Item) -> Option<T>,
        default: T,
    ) -> T {
        self.read.push(key);
        let Some(item) = item_at(self.document, key) else {
            return default;
        };
        parse(item).unwrap_or_else(|| {
            self.unread.push(unread(key.join("."), item));
            default
        })
    }

    /// Every row of `[[dictionaries]]` that names one; any other is said
    /// and left out.
    fn dictionaries(&mut self) -> Vec<Shelved> {
        self.rows(DICTIONARIES, shelved).unwrap_or_default()
    }

    /// Every row of `[[feeds]]` that names a feed by a page's address, any
    /// other said and left out; `None` where the file lists none, which is
    /// what the defaults stand for.
    fn feeds(&mut self) -> Option<Vec<Feed>> {
        let is_emptied = self
            .document
            .get(FEEDS)
            .and_then(Item::as_array)
            .is_some_and(toml_edit::Array::is_empty);
        if is_emptied {
            return Some(Vec::new());
        }
        self.rows(FEEDS, feed_of)
    }

    /// Every row of the tables at `key` that `row_of` reads, any other said
    /// by its place and left out; `None` where the file has no such key, or
    /// has it as something other than tables, which is said.
    fn rows<T>(&mut self, key: &str, row_of: impl Fn(&Table) -> Option<T>) -> Option<Vec<T>> {
        let document = self.document;
        let item = document.get(key)?;
        let Some(rows) = item.as_array_of_tables() else {
            self.unread.push(unread(key.to_owned(), item));
            return None;
        };
        let mut kept = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            match row_of(row) {
                Some(read) => kept.push(read),
                None => self.unread.push(Unread::Value {
                    key: format!("{key}[{at}]"),
                    value: row.to_string().trim().replace('\n', " "),
                }),
            }
        }
        Some(kept)
    }

    /// Says each key of the document no setting was read at, by its place:
    /// `volume`, `paths.weights`, `dictionaries[0].source`. `[keys]` is not
    /// looked in: a command it does not know is said by the keymap. Asked
    /// once every setting has been taken.
    fn unknown(&mut self) {
        let document = self.document;
        let is_read = |at: &[&str]| self.read.contains(&at);
        for (key, _) in document.iter() {
            if !TABLES.contains(&key) && !is_read(&[key]) {
                self.unread.push(Unread::Key {
                    key: key.to_owned(),
                });
            }
        }
        if let Some(paths) = document.get(PATHS).and_then(Item::as_table_like) {
            for (key, _) in paths.iter() {
                if !is_read(&[PATHS, key]) {
                    self.unread.push(Unread::Key {
                        key: format!("{PATHS}.{key}"),
                    });
                }
            }
        }
        for (table, row_keys) in [(DICTIONARIES, DICTIONARY_ROW), (FEEDS, FEED_ROW)] {
            let Some(rows) = document.get(table).and_then(Item::as_array_of_tables) else {
                continue;
            };
            for (at, row) in rows.iter().enumerate() {
                let strays = row.iter().filter(|(key, _)| !row_keys.contains(key));
                self.unread.extend(strays.map(|(key, _)| Unread::Key {
                    key: format!("{table}[{at}].{key}"),
                }));
            }
        }
    }

    /// Every entry of `[keys]` that is a list of keys; any other is said
    /// and left out.
    fn keys(&mut self) -> Vec<(String, Vec<String>)> {
        let Some(item) = self.document.get(KEYS) else {
            return Vec::new();
        };
        let Some(table) = item.as_table_like() else {
            self.unread.push(unread(KEYS.to_owned(), item));
            return Vec::new();
        };
        let mut keys = Vec::new();
        for (line, value) in table.iter() {
            match key_list(value) {
                Some(list) => keys.push((line.to_owned(), list)),
                None => self.unread.push(unread(format!("{KEYS}.{line}"), value)),
            }
        }
        keys
    }
}

/// What is said of the value at `key`, which did not read.
fn unread(key: String, item: &Item) -> Unread {
    Unread::Value {
        key,
        value: item.to_string().trim().to_owned(),
    }
}

/// One row of the list: a name, a file unless it is CC-CEDICT's, whether
/// it is enabled, which it is unless it says not, and the fetch that wrote
/// it, if one did.
fn shelved(row: &Table) -> Option<Shelved> {
    let name = row.get(NAME)?.as_str()?.trim();
    let file = match row.get(FILE) {
        None => None,
        Some(file) => Some(unless_empty(file.as_str()?)?),
    };
    let is_enabled = match row.get(ENABLED) {
        None => true,
        Some(enabled) => enabled.as_bool()?,
    };
    let fetched = row
        .get(FETCHED)
        .and_then(|fetched| unless_empty(fetched.as_str()?));
    let is_named = !name.is_empty() && (file.is_some() || name == CEDICT);
    is_named.then(|| Shelved {
        name: name.to_owned(),
        file,
        is_enabled,
        fetched,
    })
}

/// One row of the feeds: a name, and an `http` or `https` address.
fn feed_of(row: &Table) -> Option<Feed> {
    let name = row.get(NAME)?.as_str()?.trim();
    let url = row.get(URL)?.as_str()?.trim();
    (!name.is_empty() && is_url(url)).then(|| Feed {
        name: name.to_owned(),
        url: url.to_owned(),
    })
}

/// A list of keys, each spelled as a string.
fn key_list(item: &Item) -> Option<Vec<String>> {
    item.as_array()?
        .iter()
        .map(|key| key.as_str().map(str::to_owned))
        .collect()
}

/// What is at `key`, a path of tables and then the key in the last.
fn item_at<'a>(document: &'a DocumentMut, key: &[&str]) -> Option<&'a Item> {
    let (last, tables) = key.split_last()?;
    let mut table: &dyn toml_edit::TableLike = document.as_table();
    for name in tables {
        table = table.get(name)?.as_table_like()?;
    }
    table.get(last)
}

/// A string item read by `named`.
fn text_of<T>(named: impl Fn(&str) -> Option<T>) -> impl Fn(&Item) -> Option<T> {
    move |item| item.as_str().and_then(&named)
}

/// A speed, written as a number - `1.25`, or `2` - that is one of the
/// steps.
fn speed_of(item: &Item) -> Option<Speed> {
    let number = item
        .as_float()
        .or_else(|| item.as_integer().map(|whole| whole as f64))?;
    Speed::of(number)
}

fn path_of(item: &Item) -> Option<PathBuf> {
    item.as_str().map(in_data)
}

pub(super) fn path_unless_empty(text: &str) -> Option<PathBuf> {
    unless_empty(text).map(in_data)
}
