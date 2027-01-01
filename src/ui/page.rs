//! The reader in a page of a browser: the terminal's cells on a canvas, under
//! a bar of the page's own, which is told what to say and in which colours.

mod pictures;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use bevy_app::{AppExit, First, Last, Update};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, IntoScheduleConfigs, Local, Res, ResMut};
use bevy_input::keyboard::Key;
use bevy_window::WindowTheme;
use plurimus::backend::web::{GridFit, WebPlugin};
use plurimus::input::KeyModifiers;
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::style::Color;
use plurimus::render::{
    CompositeSystems, FrameBuffer, TerminalRenderAppExt, TerminalRenderSystems,
};
use plurimus::terminal::TerminalSize;
use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::background;
use crate::client::fetch::run as fetch;
use crate::client::files;
use crate::client::voice::thread;
use crate::reader::{Book, Reader};
use crate::ui::app::{Session, Threads, build};
use crate::ui::book::fetch::settle_fetch;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::dictionaries::import_chosen;
use crate::ui::chrome::open::{Opening, add_open_at_start};
use crate::ui::chrome::toast::Toasts;
use crate::ui::chrome::words::land_on_word;
use crate::ui::halves::draw_halves_again;
use crate::ui::reading::pictures::PictureSizes;
use crate::ui::reading::pictures::uncovered::uncover;
use crate::ui::reading::saved::{Saved, take_in};
use crate::ui::settings::{Preferences, SaidIn, Screen};
use crate::ui::voice::playback::sink;

use pictures::add_pictures;

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Writes `text` wherever the page says `id`.
    fn say(id: &str, text: &str);
    /// Notes the language the page is in, by its tag.
    #[wasm_bindgen(js_name = sayIn)]
    fn say_in(tag: &str);
    /// Leaves out of sight what of the canvas is beyond its `columns` by
    /// `rows` cells of `font` at `px`, which its renderer always clears to
    /// black. Answers how many times as tall as it is wide a cell is.
    fn trim(columns: u16, rows: u16, font: &str, px: f32) -> f32;
    /// Gives the page the CSS `colour` for the role `name`.
    fn dress(name: &str, colour: &str);
    /// Names the tab after the book called `title`, or after the page alone
    /// where that is empty: nothing is open, or its file gave it no title.
    fn entitle(title: &str);
}

/// The element the canvas goes in.
const PARENT: &str = "reader";

/// The keys left to the browser, held with Ctrl or a Mac's Command: its zoom.
const ZOOM_KEYS: [&str; 4] = ["+", "=", "-", "0"];

/// What the reader is drawn in.
#[derive(Debug)]
pub struct Canvas {
    /// The CSS family.
    pub font: String,
    /// The size of its text, in CSS pixels.
    pub px: f32,
}

/// What the page's script hands the reader while it reads.
#[derive(Debug)]
pub enum Handed {
    /// A file the reader chose, and where the browser is to keep it.
    Chosen(PathBuf, Vec<u8>),
    /// The files of a dictionary the reader chose, which the script holds.
    Dictionary(Vec<PathBuf>),
    /// The book asked for, from where the browser keeps it.
    Kept(PathBuf, Vec<u8>),
    /// The browser no longer has the book asked for.
    NoBook,
    /// It refused to keep a book, or else a reader's place, words or settings.
    NotKept { is_book: bool },
    /// Whether it asks for a light page.
    Light(bool),
}

thread_local! {
    /// What was handed over since the last frame.
    static HANDED: RefCell<Vec<Handed>> = const { RefCell::new(Vec::new()) };
    /// The frame last read, and whether another is to be.
    static DRAWN: RefCell<String> = const { RefCell::new(String::new()) };
    static IS_ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Hands `what` to the reader, for its next frame.
pub fn hand_over(what: Handed) {
    HANDED.with_borrow_mut(|handed| handed.push(what));
}

/// Starts the reader on `canvas` and answers at once: the browser's frames
/// carry it on.
pub fn run(
    canvas: Canvas,
    reader: Arc<Reader>,
    book: Option<Book>,
    threads: Threads,
    session: Session,
) -> AppExit {
    let mut app = build(reader, book, threads, session);
    (app.world_mut().resource_mut::<Preferences>()).draw_on(Screen::Page);
    let web = WebPlugin::new()
        .parent(PARENT)
        .font(canvas.font.clone())
        .fit(GridFit::Px(canvas.px))
        .passthrough(zoom_keys());
    app.add_plugins(web);
    let pumps = (sink::pump, thread::pump, fetch::pump, background::pump);
    app.add_systems(First, pumps);
    add_open_at_start(&mut app);
    let take = take_what_was_handed
        .after(settle_fetch)
        .before(land_on_word);
    app.add_systems(Update, take);
    let dressings = (
        say_in_the_bar,
        name_the_tab,
        colour_the_bar,
        trim_the_canvas(canvas),
    );
    app.add_systems(Last, dressings);
    add_pictures(&mut app);
    // It marks cells, and a picture is looked for in cells as they are.
    let halves = leave_no_halves.after(uncover);
    app.add_terminal_systems(CompositeSystems::PostProcess, halves);
    app.add_terminal_systems(TerminalRenderSystems::Cleanup, note_what_is_drawn);
    app.run()
}

/// What the page last showed, a line for each of its rows, for the script that
/// tries a release out: the frame after one was asked for, so it is asked for
/// until it holds what is waited for.
pub fn drawn() -> String {
    IS_ASKED.set(true);
    DRAWN.with_borrow(Clone::clone)
}

fn leave_no_halves(mut frame: ResMut<FrameBuffer>, mut before: Local<Buffer>) {
    if *before == frame.0 {
        return;
    }
    draw_halves_again(&before, &mut frame.0);
    before.area = frame.0.area;
    before.content.clone_from(&frame.0.content);
}

fn note_what_is_drawn(frame: Res<FrameBuffer>) {
    if IS_ASKED.take() {
        let width = usize::from(frame.0.area.width).max(1);
        let rows = frame.0.content.chunks(width);
        let read = |row: &[plurimus::ratatui_core::buffer::Cell]| -> String {
            row.iter().map(|cell| cell.symbol()).collect()
        };
        DRAWN.set(rows.map(read).collect::<Vec<_>>().join("\n"));
    }
}

/// Trims the canvas, and lays pictures out by its cells.
fn trim_the_canvas(canvas: Canvas) -> impl FnMut(Res<TerminalSize>, ResMut<PictureSizes>) {
    move |size, mut sizes| {
        if size.is_changed() {
            let cell = trim(size.cols, size.rows, &canvas.font, canvas.px);
            PictureSizes::fit_cells(sizes.reborrow(), 1.0, cell);
        }
    }
}

/// Each of [`ZOOM_KEYS`] as each keyboard presses it.
fn zoom_keys() -> impl Iterator<Item = (Key, KeyModifiers)> {
    let held = KeyModifiers::none();
    let holds = [
        held.with_ctrl(true),
        held.with_ctrl(true).with_shift(true),
        held.with_super_key(true),
        held.with_super_key(true).with_shift(true),
    ];
    ZOOM_KEYS
        .into_iter()
        .flat_map(move |key| holds.map(|held| (Key::Character(key.into()), held)))
}

/// Opens the books, adds the words and the dictionaries, and notes what else
/// the page's script handed over.
fn take_what_was_handed(
    mut opening: Opening,
    mut toasts: ResMut<Toasts>,
    mut preferences: ResMut<Preferences>,
    mut saved: ResMut<Saved>,
    mut commands: Commands,
) {
    for handed in HANDED.take() {
        match handed {
            Handed::Chosen(at, bytes) => {
                if take_in(&at, &bytes, &mut saved, &mut toasts) {
                    continue;
                }
                files::hold(at.clone(), bytes);
                if opening.open_file(&at, &mut toasts) {
                    files::keep_held();
                }
            }
            Handed::Dictionary(files) => {
                commands.run_system_cached_with(import_chosen, files);
            }
            Handed::Kept(at, bytes) => {
                files::hold(at.clone(), bytes);
                opening.open_file(&at, &mut toasts);
            }
            Handed::NoBook => {
                files::none_came();
                toasts.warn(t!("page.book-gone"));
            }
            Handed::NotKept { is_book: true } => toasts.warn(t!("page.book-not-kept")),
            Handed::NotKept { is_book: false } => toasts.warn(t!("page.not-kept")),
            Handed::Light(true) => Preferences::see_desktop(&mut preferences, WindowTheme::Light),
            Handed::Light(false) => Preferences::see_desktop(&mut preferences, WindowTheme::Dark),
        }
    }
}

/// Says the page's own words in the language the reader is in.
fn say_in_the_bar(said_in: Res<SaidIn>) {
    if !said_in.is_changed() {
        return;
    }
    let locale = said_in.0.code();
    say_in(locale);
    for (id, text) in super::page_words::said(locale) {
        say(id, &text);
    }
}

/// Names the browser's tab after what is open.
fn name_the_tab(opened: Res<Opened>) {
    if opened.is_changed() {
        entitle(opened.title());
    }
}

/// Draws the page in the reader's colours.
fn colour_the_bar(preferences: Res<Preferences>) {
    if !preferences.is_changed() {
        return;
    }
    let palette = preferences.palette();
    let ground = palette.ground;
    let roles = [
        ("ground", ground.map(|ground| ground.bg)),
        ("ink", ground.map(|ground| ground.fg)),
        ("dim", palette.dim.fg),
        ("line", palette.border.fg),
        ("accent", palette.accent.fg),
        ("raised", palette.focus.bg),
    ];
    for (name, colour) in roles {
        if let Some(Color::Rgb(red, green, blue)) = colour {
            dress(name, &format!("rgb({red} {green} {blue})"));
        }
    }
}
