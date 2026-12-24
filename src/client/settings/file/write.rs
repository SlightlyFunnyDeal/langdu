//! One key of the file, or one of its lists, written back, leaving the rest
//! as the reader wrote it.

use std::fs::File;
use std::io::ErrorKind;
use std::path::Path;

use rust_i18n::t;
use toml_edit::{DocumentMut, Item, Table, Value, value};

use super::{
    AUTO_QUEUE, AUTO_TRANSLATE, CARD_READING, CPU, DICTIONARIES, DICTIONARY, ENABLED, FACE, FEEDS,
    FETCHED, FILE, LANGUAGE, MODELS, NAME, PICTURE_PAUSE, PICTURES, PINYIN, SPEAKER, SPEED, THEME,
    TONES, TOUCH, TRANSLATOR, URL, VOICE, ZOOM,
};
use crate::client::files::write_whole;
use crate::client::news::Feed;
use crate::client::settings::{Setting, Settings, VOICES_OWN};
use crate::client::shelf::Shelved;
use crate::client::voice::VoiceKind;

/// Writes `setting` into the file at `path`, leaving everything else in
/// it as it was, and making the file and its directory where there are
/// none.
///
/// # Errors
///
/// The file is there and cannot be read, is not TOML - it is then left as
/// it is rather than written over - or cannot be written. Writing takes the
/// directory it is in as well as the file: the new file is made beside it.
pub fn write(path: &Path, setting: &Setting) -> Result<(), String> {
    rewrite(path, |text| with_setting(text, setting))
}

/// Writes the list of dictionaries into the file at `path` in place of the
/// one there, leaving everything else as [`write()`] does.
///
/// # Errors
///
/// As [`write()`].
pub fn write_shelf(path: &Path, shelf: &[Shelved]) -> Result<(), String> {
    rewrite(path, |text| with_shelf(text, shelf))
}

/// Writes the followed feeds into the file at `path` in place of the ones
/// there, leaving everything else as [`write()`] does.
///
/// # Errors
///
/// As [`write()`].
pub fn write_feeds(path: &Path, feeds: &[Feed]) -> Result<(), String> {
    rewrite(path, |text| with_feeds(text, feeds))
}

/// The file at `path` read, put through `edit`, and written back whole.
///
/// A link is written through, so it stays a link, and the file is read
/// through a handle that could write it, so one the reader made read-only
/// is refused rather than replaced.
fn rewrite(path: &Path, edit: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
    let refused = |error: String| {
        t!("settings.unwritable", path = path.display(), error = error).into_owned()
    };
    let at = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let opened = File::options().read(true).write(true).open(&at);
    let text = match opened.and_then(std::io::read_to_string) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(refused(error.to_string())),
    };
    let kept = edit(&text).map_err(refused)?;
    write_whole(&at, kept.as_bytes()).map_err(|error| refused(error.to_string()))
}

/// `text` with `setting` written in, a value's own trailing comment kept.
/// Another voice than the one written takes [`VOICES_OWN`] out with it, as
/// [`Settings::apply`] does.
fn with_setting(text: &str, setting: &Setting) -> Result<String, String> {
    let mut document: DocumentMut = text.parse().map_err(|error| format!("{error}"))?;
    if let Setting::Voice(voice) = setting {
        let written = document.get(VOICE[0]).and_then(Item::as_str);
        let was = written.and_then(VoiceKind::named);
        if was.unwrap_or(Settings::default().voice) != *voice {
            for own in &VOICES_OWN {
                remove_at(&mut document, keyed(own).0);
            }
        }
    }
    let (key, mut value) = keyed(setting);
    let (last, tables) = key.split_last().expect("every key has a name");
    let mut table = document.as_table_mut();
    for name in tables {
        table = table
            .entry(name)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_mut()
            .ok_or_else(|| t!("settings.not-a-table", key = name).into_owned())?;
    }
    if let Some(replaced) = table.get(last).and_then(Item::as_value) {
        *value.decor_mut() = replaced.decor().clone();
    }
    table[last] = Item::Value(value);
    Ok(document.to_string())
}

/// `text` with its list of dictionaries replaced by `shelf`.
fn with_shelf(text: &str, shelf: &[Shelved]) -> Result<String, String> {
    let rows = shelf.iter().map(|row| {
        let mut table = Table::new();
        table[NAME] = value(row.name.as_str());
        if let Some(file) = &row.file {
            table[FILE] = value(file.as_str());
        }
        table[ENABLED] = value(row.is_enabled);
        if let Some(fetched) = &row.fetched {
            table[FETCHED] = value(fetched.as_str());
        }
        table
    });
    with_rows(text, DICTIONARIES, rows)
}

/// `text` with its followed feeds replaced by `feeds`.
fn with_feeds(text: &str, feeds: &[Feed]) -> Result<String, String> {
    // An empty array of tables writes nothing, which would read back as no
    // list at all and bring the defaults back.
    if feeds.is_empty() {
        let mut document: DocumentMut = text.parse().map_err(|error| format!("{error}"))?;
        document[FEEDS] = value(toml_edit::Array::new());
        return Ok(document.to_string());
    }
    let rows = feeds.iter().map(|feed| {
        let mut table = Table::new();
        table[NAME] = value(feed.name.as_str());
        table[URL] = value(feed.url.as_str());
        table
    });
    with_rows(text, FEEDS, rows)
}

/// `text` with the tables at `key` replaced by `rows`.
fn with_rows(text: &str, key: &str, rows: impl Iterator<Item = Table>) -> Result<String, String> {
    let mut document: DocumentMut = text.parse().map_err(|error| format!("{error}"))?;
    document[key] = Item::ArrayOfTables(rows.collect());
    Ok(document.to_string())
}

/// Takes out what is at `key`, wherever [`item_at`](super::item_at) would find it.
fn remove_at(document: &mut DocumentMut, key: &[&str]) -> Option<Item> {
    let (last, tables) = key.split_last()?;
    let mut table: &mut dyn toml_edit::TableLike = document.as_table_mut();
    for name in tables {
        table = table.get_mut(name)?.as_table_like_mut()?;
    }
    table.remove(last)
}

/// Where `setting` is kept in the file, and what it is written as.
fn keyed(setting: &Setting) -> (&'static [&'static str], Value) {
    match setting {
        Setting::Language(language) => (LANGUAGE, language.name().into()),
        Setting::Theme(theme) => (THEME, theme.name().into()),
        Setting::Face(face) => (FACE, face.name().into()),
        Setting::Voice(voice) => (VOICE, voice.name().into()),
        Setting::Speaker(speaker) => (SPEAKER, speaker.as_str().into()),
        Setting::Cpu(cpu) => (CPU, (*cpu).into()),
        Setting::AutoQueue(auto_queue) => (AUTO_QUEUE, (*auto_queue).into()),
        Setting::AutoTranslate(is_on) => (AUTO_TRANSLATE, (*is_on).into()),
        Setting::Touch(touch) => (TOUCH, (*touch).into()),
        Setting::Pictures(pictures) => (PICTURES, (*pictures).into()),
        Setting::PicturePause(is_on) => (PICTURE_PAUSE, (*is_on).into()),
        Setting::Tones(tones) => (TONES, (*tones).into()),
        Setting::Pinyin(pinyin) => (PINYIN, (*pinyin).into()),
        Setting::CardReading(reading) => (CARD_READING, reading.name().into()),
        Setting::Speed(speed) => (SPEED, f64::from(speed.factor()).into()),
        Setting::Zoom(zoom) => (ZOOM, i64::from(zoom.pixels()).into()),
        Setting::Models(models) => (MODELS, models.as_str().into()),
        Setting::Translator(translator) => (TRANSLATOR, translator.as_str().into()),
        Setting::Dictionary(dictionary) => (DICTIONARY, dictionary.as_str().into()),
    }
}
