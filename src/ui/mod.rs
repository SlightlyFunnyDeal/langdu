//! The reader `langdu` opens, in a terminal, a window or a page of a browser.

mod app;
mod book;
mod chrome;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
mod frames;
#[cfg(any(target_arch = "wasm32", test))]
mod halves;
#[cfg(target_arch = "wasm32")]
mod page;
#[cfg(any(target_arch = "wasm32", test))]
mod page_words;
mod queue;
mod quit;
mod reading;
mod settings;
#[cfg(not(target_arch = "wasm32"))]
mod terminal;
#[cfg(test)]
mod test_harness;
#[cfg(test)]
mod tests;
mod text;
mod voice;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

#[cfg(target_arch = "wasm32")]
pub(crate) use self::page::{Canvas, Handed, drawn, hand_over};
pub use self::text::byte_size;
use crate::epub::Narrator;
use crate::reader::{Book, Reader};
use bevy_app::AppExit;

use crate::client::fetch::Fetchable;
use crate::client::files;
use crate::client::kept::Kept;
use crate::client::open::{Loaded, load_book, source_of};
use crate::client::paths::{cache_dir, data_dir};
use crate::client::session;
use crate::client::settings::Settings;
use crate::client::shelf::{dictionaries_dir, load_reader};
use crate::client::voice::HeldThread;
use crate::client::words::{load, words_file};
use crate::common::command::IN_A_PAGE;
use crate::common::i18n::Locale;
use crate::ui::app::{Session, Threads};
use crate::ui::book::reread::RereadFrom;
use crate::ui::reading::saved::Saved;
use crate::ui::reading::welcome::{Equipment, Piece};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use crate::ui::voice::playback::Player;
use crate::ui::voice::speech::{Checkpoints, Speech};
use crate::ui::voice::voicing::Voicing;
use rust_i18n::t;

use crate::ui::book::kept::Copies;
use crate::ui::book::pieces::PieceReach;
use crate::ui::chrome::news::NewsReach;
use crate::ui::chrome::theme::GROUND_VARIABLE;
use crate::ui::settings::Preferences;

/// What the command line and the settings file settle about a reading
/// session, as plain values the binary's own parser fills in.
#[derive(Debug, Clone)]
pub struct TuiSettings {
    /// The book, page or text to open; nothing opens the reader empty.
    pub book: Option<PathBuf>,
    /// Every setting in force: the file's, with the command line's over it.
    pub settings: Settings,
    /// Sentences the Qwen3 voice synthesizes in one pass, or its default.
    pub batch: Option<u16>,
    /// Whether nothing is written to disk.
    pub no_cache: bool,
    /// Where a setting changed in the reader is kept; nowhere, for none.
    pub settings_file: Option<PathBuf>,
    /// What of that file did not read, said in the reader's language.
    pub unread: Vec<String>,
    /// The language the platform asks for, which `auto` comes to.
    pub system_locale: Locale,
}

/// Reads in the terminal until the reader quits.
///
/// # Errors
///
/// Why the reader could not start.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(args: &TuiSettings) -> Result<ExitCode, String> {
    read_with(args, false, terminal::run)
}

/// Reads in a window until the reader quits.
///
/// # Errors
///
/// Why the reader could not start, its faces not reading among them. A book or a named CC-CEDICT that will not read does not end the
/// start: the window opens without it and says why.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_desktop(args: &TuiSettings) -> Result<ExitCode, String> {
    desktop::load_faces()?;
    read_with(args, true, desktop::run)
}

/// Starts the reader in a page of a browser, drawn on `canvas`, and answers
/// at once: the browser's frames carry it on.
///
/// # Errors
///
/// Why the reader could not start.
#[cfg(target_arch = "wasm32")]
pub fn run_page(args: &TuiSettings, canvas: Canvas) -> Result<(), String> {
    read_with(args, true, |reader, book, threads, session| {
        page::run(canvas, reader, book, threads, session)
    })
    .map(drop)
}

/// Reads the files, starts the voice and runs `frontend` over them until
/// the reader quits, the voice stopped after it; or why it could not start.
/// With `carry`, what [`read_files`] carries is said in the reader instead.
fn read_with(
    args: &TuiSettings,
    carry: bool,
    frontend: impl FnOnce(Arc<Reader>, Option<Book>, Threads, Session) -> AppExit,
) -> Result<ExitCode, String> {
    let (checkpoints, reader, loaded, left_out) = prepared(args, carry)?;
    let narrator = session::narrator(&checkpoints);
    let equipment = equipment(args, &checkpoints);
    let opened = args
        .book
        .as_deref()
        .zip(loaded.as_ref())
        .map(|(path, loaded)| (path, loaded.is_epub));
    let book = loaded.map(|loaded| loaded.book);

    let voice = args.settings.voice_settings(args.batch);
    let (speech, synthesis) = crate::client::voice::Speech::spawn(
        checkpoints,
        Arc::clone(&reader),
        voice.cpu,
        args.batch.map(usize::from),
    );
    let held = HeldThread::new(synthesis);
    let voicing = Voicing::new(held.clone(), voice, Arc::clone(&reader));
    let exit = frontend(
        reader,
        book,
        Threads {
            speech: Speech(speech),
            player: Player::spawn(),
            voicing,
        },
        session(args, narrator, opened, equipment, left_out),
    );
    // Whichever thread the reader left running, picking voices. In a page
    // the reader has only started.
    if !IN_A_PAGE {
        held.stop();
    }

    Ok(match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    })
}

/// Where bookmarks are kept, beside the clips rather than among them.
const POSITIONS: &str = "positions";

/// Where the voice and the translator were looked for, and whether each was
/// there.
fn equipment(args: &TuiSettings, checkpoints: &Checkpoints) -> Equipment {
    Equipment {
        voice: Piece::voice(checkpoints),
        translator: Piece {
            path: args.settings.translator.clone(),
            is_present: checkpoints.has_translator(),
            fetch: Fetchable::translator_in(&args.settings.translator),
        },
    }
}

/// What this session keeps, may do of its own accord, and was opened from:
/// `opened`, the book named and read, and whether it is an EPUB.
///
/// `--no-cache` is a session with neither directory, so one that keeps
/// nothing remembers no place either - and imports nothing, having nowhere
/// to put what a book carried.
fn session(
    args: &TuiSettings,
    narrator: Narrator,
    opened: Option<(&Path, bool)>,
    equipment: Equipment,
    left_out: Vec<String>,
) -> Session {
    let cached = (!args.no_cache).then(cache_dir);
    let large = large_cache(args);
    let (clips, translations) = session::caches(
        large.clone(),
        args.settings.voice,
        &narrator,
        &args.settings.translator,
    );
    let (saved, unsaved) = saved_words(!args.no_cache);
    Session {
        clips: ClipCache(clips),
        translations: TranslationCache(translations),
        positions: cached.as_ref().map(|dir| dir.join(POSITIONS)),
        saved,
        origin: opened.map(|(book, _)| origin_of(book)),
        narrator,
        // Only an EPUB may carry audio, which opening the book has already
        // settled - so the import is not left to find out by failing.
        narration: opened
            .filter(|&(_, is_epub)| is_epub)
            .map(|(book, _)| book.to_owned()),
        equipment,
        preferences: Preferences::new(
            args.settings.clone(),
            args.settings_file.clone(),
            dictionaries_dir(),
            args.system_locale,
            std::env::var(GROUND_VARIABLE).ok(),
        ),
        unread: args
            .unread
            .iter()
            .cloned()
            .chain(left_out)
            .chain(unsaved)
            .collect(),
        kept: Copies::new(kept(args)),
        reread: RereadFrom {
            cedict: args.settings.dictionary.clone(),
            cache: large,
        },
        pieces: PieceReach::online(),
        news: NewsReach::online(
            cached.as_deref(),
            (!args.no_cache).then(data_dir).as_deref(),
        ),
    }
}

/// Where the clips and the compiled dictionary are kept: nowhere in a page
/// either, whose browser is given only what is small.
fn large_cache(args: &TuiSettings) -> Option<PathBuf> {
    (!args.no_cache && !IN_A_PAGE).then(cache_dir)
}

/// Where copies of articles and pastes are kept: nowhere under `--no-cache`.
fn kept(args: &TuiSettings) -> Option<Kept> {
    (!args.no_cache).then(Kept::in_data)
}

/// The words saved before, and what is said where they would not read.
///
/// A list that is there and cannot be read is left alone: the session
/// keeps its own in memory rather than write over one it never saw.
fn saved_words(is_kept: bool) -> (Saved, Option<String>) {
    if !is_kept {
        return (Saved::default(), None);
    }
    let file = words_file();
    match load(&file) {
        Ok(words) => (Saved::kept_in(words, Some(file)), None),
        Err(why) => {
            let said = t!("words.not-read", path = file.display(), why = why);
            (Saved::default(), Some(said.into_owned()))
        }
    }
}

/// Where a book named on the command line came from, as a list of books
/// read before opens it again from anywhere: a file by its whole path, a
/// page by its address.
fn origin_of(book: &Path) -> PathBuf {
    match source_of(book, None) {
        Some(file) => files::absolute(file),
        None => book.to_owned(),
    }
}

/// The dictionaries read through `load` with the CC-CEDICT built in, as a
/// named one that would not read for `why` gives way to it: said first
/// among what was left out.
///
/// # Errors
///
/// What `load` refuses.
pub(crate) fn built_in_instead(
    why: &str,
    load: impl Fn(Option<&Path>) -> Result<(Reader, Vec<String>), String>,
) -> Result<(Reader, Vec<String>), String> {
    let (reader, mut left_out) = load(None)?;
    let why = t!("open.built-in-instead", error = why).into_owned();
    tracing::warn!("{why}");
    left_out.insert(0, why);
    Ok((reader, left_out))
}

/// Everything the command line settles before a terminal is taken over:
/// the voice, the dictionary, and the book.
///
/// # Errors
///
/// The voice settings refused, or what [`read_files`] refuses.
fn prepared(
    args: &TuiSettings,
    carry: bool,
) -> Result<(Checkpoints, Arc<Reader>, Option<Loaded>, Vec<String>), String> {
    let checkpoints = session::checkpoints(&args.settings.voice_settings(args.batch))?;
    let (reader, loaded, left_out) = read_files(args, carry)?;
    Ok((checkpoints, Arc::new(reader), loaded, left_out))
}

/// The dictionaries and the book, all read before any terminal is taken
/// over, so that no failure is a flash of an alternate screen, and what of
/// the dictionaries was left out.
///
/// With `carry`, a named CC-CEDICT that will not read gives way to the one
/// built in, and a book that will not open to none, each said among what was
/// left out: a window has no terminal to say it in, and opens on the books
/// read before instead.
///
/// # Errors
///
/// CC-CEDICT or the book could not be read, or the book is neither an EPUB
/// nor text; with `carry`, only the CC-CEDICT built in.
fn read_files(
    args: &TuiSettings,
    carry: bool,
) -> Result<(Reader, Option<Loaded>, Vec<String>), String> {
    let cedict = args.settings.dictionary.as_deref();
    let load = |cedict: Option<&Path>| {
        load_reader(
            cedict,
            &args.settings.dictionaries,
            &dictionaries_dir(),
            large_cache(args).as_deref(),
        )
    };
    let (reader, mut left_out) = match load(cedict) {
        Err(why) if carry && cedict.is_some() => built_in_instead(&why, load)?,
        Err(why) if cedict.is_some() => {
            return Err(format!("{why}\n{}", t!("open.dictionary-hint")));
        }
        read => read?,
    };
    let kept = kept(args);
    let loaded = match args
        .book
        .as_deref()
        .map(|book| load_book(book, kept.as_ref(), args.settings.pictures))
        .transpose()
    {
        Err(why) if carry => {
            tracing::warn!("{why}");
            left_out.push(why);
            None
        }
        loaded => loaded?,
    };
    if loaded.is_some() {
        tracing::info!("the book was opened");
    }
    Ok((reader, loaded, left_out))
}
