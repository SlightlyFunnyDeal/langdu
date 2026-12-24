//! Headless test support: the frame the presenter would have written, and
//! input written straight into the message queue.
//!
//! Written against plurimus's public API before `plurimus::testing`
//! existed; the overlap with it is kept here until langdu moves to it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::epub::Narrator;
use crate::reader::{Book, Reader};
use bevy_app::{App, AppExit, Last};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Component, MessageReader, Mut, ResMut, Resource, With};
use bevy_ecs::system::SystemState;
use plurimus::input::PasteMessage;
use plurimus::terminal::TerminalSize;

use crate::client::fetch::Fetchable;
use crate::client::settings::Settings;
use crate::common::command::find;
use crate::common::i18n::Locale;
use crate::ui::app::{Session, Threads, build};
use crate::ui::chrome::keys::{Holder, Keyboard};
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::kept::Kept;
use crate::ui::reading::navigate::Focus;
use crate::ui::reading::page::View;
use crate::ui::reading::saved::Saved;
use crate::ui::reading::state::Reading;
use crate::ui::reading::welcome::{Equipment, Piece};
use crate::ui::settings::Preferences;

use crate::common::command::Args;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::toast::Toasts;

use crate::client::voice::{HeldThread, VoiceKind};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use crate::ui::voice::playback::Player;
use crate::ui::voice::speech::{Speech, SpeechDouble};
use crate::ui::voice::voicing::Voicing;
mod frame;
mod keys;
mod opening;
mod pieces;
mod pointer;
mod speaking;
mod tasks;

pub use frame::{
    composed_frame, frame_buffer, last_row, line_with, mark_of, page_mark_at, page_rows, placed_at,
    styled_page_rows, symbol_at,
};
use keys::press_under;
pub use keys::{character, hold_key, hold_under, press_alted, press_burst, press_chord, press_key};

pub use opening::{
    choose_file, clear_shelved, headless_parts_app, headless_start_app, is_drawn_in, is_opening,
    open_overlay, open_paste, open_saved_word, opened_title, press_shifted, read_text,
    shelved_file, style_of_glyph,
};
pub use pieces::{
    agree, arriving, confirm, fetch_ended, fetch_started, staged_dictionary, with_qwen3_fetched,
    without_translator, without_voice,
};
pub use pointer::{
    click_at, column_of, double_click_at, drawn_at, drawn_cell, marked, popup, press_at,
    release_at, target_of, touch_on, wheel_at,
};

pub use speaking::{answer_speech, fixture_english, fixture_english_again, speech_double, voiced};
pub use tasks::{fetching, task_rows};

pub use crate::client::fixtures::{
    SAMPLE_RATE, fixture_book, fixture_clip, fixture_reader, fixture_spoken, temp_dir,
};

/// What holds the keyboard.
pub fn holder(app: &mut App) -> Holder {
    app.world_mut()
        .run_system_cached(|keyboard: Keyboard| keyboard.holder())
        .expect("the gate")
}

/// Wide enough for a few columns of Chinese and tall enough to page.
const SIZE: TerminalSize = TerminalSize::new(80, 24);

/// Sentences one request carries under test. More than one, so that what
/// the tests drive is the batched path a reader gets, and few enough that a
/// two-sentence fixture still fills a batch.
pub const BATCH: usize = 2;

/// An app with no terminal behind it, ticked once so its screen exists.
pub fn headless_app() -> App {
    headless_book_app(None)
}

/// The same, holding `book` from the moment it starts, which is what a
/// file named on the command line gives it.
pub fn headless_book_app(book: Option<Book>) -> App {
    headless_reading_app(book, None)
}

/// The same again, remembering where books were left under `positions`,
/// which is what a session that outlives itself needs.
pub fn headless_reading_app(book: Option<Book>, positions: Option<PathBuf>) -> App {
    headless_session_app(book, fixture_session(positions))
}

/// What the fixture session says it was started with: everything there,
/// where a session started in the checkout would find it.
pub fn fixture_equipment() -> Equipment {
    let present = |path: &str, fetch| Piece {
        path: PathBuf::from(path),
        is_present: true,
        fetch: Some(fetch),
    };
    Equipment {
        voice: present("models/qwen3-tts-0.6b", Fetchable::Qwen3),
        translator: present("models/qwen3-0.6b", Fetchable::Translator),
    }
}

/// The session the headless apps are started with, keeping bookmarks
/// under `positions` if it is given.
pub fn fixture_session(positions: Option<PathBuf>) -> Session {
    Session {
        clips: ClipCache::default(),
        translations: fixture_translations(None),
        narrator: fixture_narrator(),
        origin: None,
        equipment: fixture_equipment(),
        positions,
        saved: Saved::default(),
        narration: None,
        preferences: Preferences::new(
            fixture_settings(),
            None,
            harness_dictionaries(),
            Locale::ZhHant,
            None,
        ),
        unread: Vec::new(),
        news: crate::ui::chrome::news::NewsReach::offline(),
        kept: crate::ui::book::kept::Copies::default(),
        pieces: crate::ui::book::pieces::PieceReach::doubled(),
        reread: crate::ui::book::reread::RereadFrom {
            cedict: Some(fixture_cedict()),
            cache: None,
        },
    }
}

/// The committed fixture CC-CEDICT, which a rebuilt reader reads in place
/// of the one built in.
pub fn fixture_cedict() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cedict-small.u8")
}

/// Where a session the harness builds keeps an imported dictionary: never
/// the reader's own directory.
pub fn harness_dictionaries() -> PathBuf {
    std::env::temp_dir().join(format!(
        "langdu-{}-harness-dictionaries",
        std::process::id()
    ))
}

/// What the fixture session says translated the book, which is also what
/// its translation cache is keyed by.
pub const FIXTURE_TRANSLATOR: &str = "test-translator";

/// A translation cache keyed the way a real session's is, keeping what it
/// is given under `dir` if it is given one.
pub fn fixture_translations(dir: Option<PathBuf>) -> TranslationCache {
    TranslationCache(crate::client::cache::TranslationCache::on_disk(
        dir,
        FIXTURE_TRANSLATOR.to_owned(),
    ))
}

/// The settings the fixture session was started with: the defaults, but
/// reading with Qwen3, whose speakers the tests name.
pub fn fixture_settings() -> Settings {
    Settings {
        voice: VoiceKind::Qwen3,
        ..Settings::default()
    }
}

/// What the fixture session says read the book aloud.
pub fn fixture_narrator() -> Narrator {
    Narrator {
        speaker: "vivian".to_owned(),
        checkpoint: "test".to_owned(),
    }
}

/// An app over a session a test built itself, which is what a clip cache
/// of its own or an import already under way needs.
pub fn headless_session_app(book: Option<Book>, session: Session) -> App {
    headless_app_over(fixture_reader(), book, session)
}

/// An app reading through `reader`, which is what a shelf of more than one
/// dictionary needs.
///
/// Built without the Open overlay a session given no book starts on: what
/// a test drives is the reader, and the overlay is opened where it is what
/// is driven.
pub fn headless_app_over(reader: Arc<Reader>, book: Option<Book>, session: Session) -> App {
    let mut app = built_app(reader, book, session);
    app.update();
    // The first tick's news - the voice loading - lapses as unspent seconds would.
    app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
    app
}

/// An app over `session`, reading `book`, built on `base` - a skin's own
/// plugins, with no cells beneath - and dressed by `dress` before its first
/// tick.
pub fn headless_app_on(
    base: App,
    book: Option<Book>,
    session: Session,
    dress: impl FnOnce(&mut App),
) -> App {
    let build_on_base = |reader, book, threads, session| {
        crate::ui::app::build_on(base, reader, book, threads, session)
    };
    let mut app = built_with(fixture_reader(), book, session, build_on_base);
    dress(&mut app);
    app.update();
    // The first tick's news - the voice loading - lapses as unspent seconds would.
    app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
    app
}

/// The same, not yet ticked.
fn built_app(reader: Arc<Reader>, book: Option<Book>, session: Session) -> App {
    built_with(reader, book, session, build)
}

/// An app built by `build` over a silent voice and a doubled speech.
fn built_with(
    reader: Arc<Reader>,
    book: Option<Book>,
    session: Session,
    build: impl FnOnce(Arc<Reader>, Option<Book>, Threads, Session) -> App,
) -> App {
    // What the tests read off a frame is the Chinese a reader sees.
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    let (speech, double) = crate::client::voice::Speech::doubled(BATCH);
    let voicing = Voicing::new(
        HeldThread::default(),
        fixture_settings().voice_settings(None),
        Arc::clone(&reader),
    );
    let threads = Threads {
        speech: Speech(speech),
        player: Player::silent(),
        voicing,
    };
    let mut app = build(reader, book, threads, session);
    app.insert_resource(SpeechDouble(double));
    app.insert_resource(SIZE);
    app.init_resource::<Quit>();
    app.add_systems(Last, note_quit);
    app
}

/// What [`has_quit`] reads: bevy keeps a message for two frames once its
/// fixed step has run, and the fixed step goes by the clock, so on a loaded
/// machine `App::should_exit` forgets an exit a frame or two after it was
/// asked for.
#[derive(Resource, Default)]
struct Quit(bool);

fn note_quit(mut exits: MessageReader<AppExit>, mut quit: ResMut<Quit>) {
    if exits.read().next().is_some() {
        quit.0 = true;
    }
}

/// Whether the app has been asked to exit, at any frame since it was built.
pub fn has_quit(app: &App) -> bool {
    app.world().resource::<Quit>().0
}

/// Ticks once more, for an assertion about a widget spawned on the tick
/// before: a widget draws itself in the frame after the one it appears in,
/// since the pass that styles it has already run.
pub fn settle(app: &mut App) {
    app.update();
}

/// Changes a setting as the Settings tab would, and ticks once for what
/// follows from it.
pub fn change_setting(app: &mut App, setting: &crate::client::settings::Setting) {
    app.world_mut()
        .resource_mut::<crate::ui::settings::Preferences>()
        .change(setting)
        .expect("nothing is written without a file");
    settle(app);
}

/// Whether a question stands.
pub fn is_asking(app: &App) -> bool {
    app.world()
        .resource::<crate::ui::chrome::confirm::Confirm>()
        .is_asking()
}

/// How far the job at `row` has got, counted the way the board counts it.
pub fn job_progress(app: &mut App, row: usize) -> (usize, usize) {
    let world = app.world_mut();
    let mut state = SystemState::<Kept>::new(world);
    let kept = state.get(world).expect("both caches");
    world.resource::<Jobs>().rows()[row].progress(&kept.kept())
}

/// When a resource was last written, which is what everything drawn from
/// it is rebuilt by.
pub fn touched<T: bevy_ecs::prelude::Resource>(app: &App) -> u32 {
    app.world().resource_ref::<T>().last_changed().get()
}

/// What the app is reading.
pub fn reading(app: &App) -> &Reading {
    app.world().resource::<Reading>()
}

/// Which page is on screen, counted from zero.
pub fn page_index(app: &App) -> usize {
    app.world().resource::<View>().index()
}

/// Where the focus rests, which is what tells two identical words apart.
pub fn focused_span(app: &App) -> Option<std::ops::Range<usize>> {
    app.world().resource::<Focus>().span(reading(app))
}

/// Which chapter of the book is open.
pub fn chapter(app: &App) -> usize {
    app.world()
        .resource::<crate::ui::book::opened::Opened>()
        .index()
}

/// The word the focus rests on.
pub fn focused(app: &App) -> Option<&str> {
    let reading = reading(app);
    let span = app.world().resource::<Focus>().span(reading)?;
    Some(reading.word(&span))
}

/// Writes a bracketed paste, as a terminal reports one, then ticks.
pub fn paste(app: &mut App, text: &str) {
    app.world_mut().write_message(PasteMessage(text.to_owned()));
    app.update();
}

/// Asks for `line` the way the palette will, then ticks.
///
/// The same path a key goes down, so a test drives what a reader drives:
/// the line is split, the command found, and the run queued through the
/// registry rather than the system being called directly.
pub fn run_command(app: &mut App, line: &str) {
    let (token, args) = Args::split(line).expect("a command to run");
    let command = find(token).unwrap_or_else(|| panic!("{token} is not a command"));
    let world = app.world_mut();
    world.resource_scope(|world, registry: Mut<Registry>| {
        registry.run(&mut world.commands(), command, args);
    });
    world.flush();
    app.update();
}

/// Reads `text` and queues it, which is what a text being spoken into the
/// cache takes now that nothing is spoken unasked.
pub fn queue_text(app: &mut App, text: &str) {
    read_text(app, text);
    run_command(app, "queue-chapter");
}

/// The same, asking for its English instead.
pub fn translate_text(app: &mut App, text: &str) {
    read_text(app, text);
    run_command(app, "translate-chapter");
}

/// Opens the settings on the jobs tab, which is what gives its table the
/// keyboard and its cursor a row.
pub fn jobs_screen(app: &mut App) {
    run_command(app, "settings-open");
    settle(app);
    run_command(app, "tab-go 2");
    settle(app);
    settle(app);
}

/// Whether anything marked `M` stands.
pub fn is_open<M: Component>(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query_filtered::<(), With<M>>()
        .iter(world)
        .next()
        .is_some()
}

/// What the one field marked `M` holds.
pub fn typed<M: Component>(app: &mut App) -> String {
    let world = app.world_mut();
    let mut fields = world.query_filtered::<&plurimus::text::TextInput, With<M>>();
    fields
        .single(world)
        .expect("the field is spawned")
        .value()
        .to_owned()
}

/// How often, and how far apart, a thread's answer is waited for.
const WAITS: usize = 300;
const WAIT: Duration = Duration::from_millis(10);

/// Ticks until `R`, which stands for a thread still working, is gone:
/// the thread has been heard from.
pub fn until_gone<R: Resource>(app: &mut App) {
    for _ in 0..WAITS {
        settle(app);
        if !app.world().contains_resource::<R>() {
            return;
        }
        std::thread::sleep(WAIT);
    }
    panic!("the thread never answered");
}

/// What the reader was last told, whether or not it has been drawn.
pub fn said(app: &App) -> Option<&str> {
    app.world().resource::<Toasts>().latest()
}

/// The cell in the far corner from the origin.
pub const LAST_CELL: (u16, u16) = (SIZE.cols - 1, SIZE.rows - 1);
