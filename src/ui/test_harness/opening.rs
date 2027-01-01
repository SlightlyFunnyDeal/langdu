//! The ways a book is opened as a reader reaches them: the picker, and
//! the paste box read.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::reader::{Book, Reader};
use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::buffer::Cell;
use plurimus::ratatui_core::style::Style;

use super::{
    built_app, fixture_reader, fixture_session, headless_app_over, holder, press_chord,
    press_under, settle, temp_dir,
};
use crate::ui::app::Session;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::open::{OpenOverlay, add_open_at_start};
use plurimus::testing::{character, composed_buffer, press_key, send_paste};

/// The title of the book being read.
pub fn opened_title(app: &App) -> &str {
    &app.world()
        .resource::<crate::ui::book::opened::Opened>()
        .book()
        .title
}

/// A dictionary holding a word and the words inside it, and a word beside,
/// which the shared fixture's 天氣 has none of.
const PARTS_CEDICT: &str = "\
天氣 天气 [tian1 qi4] /weather/
天 天 [tian1] /sky/day/
氣 气 [qi4] /air/gas/
很好 很好 [hen3 hao3] /very good/
";

/// A reader over a dictionary in which 天氣 has the parts 天 and 氣.
pub fn headless_parts_app() -> App {
    let reader = Reader::load(PARTS_CEDICT.as_bytes()).expect("the test dictionary");
    headless_app_over(Arc::new(reader), None, fixture_session(None))
}

/// An app started as `session` given `book` starts, a way in standing
/// over the welcome where the book is none.
pub fn headless_start_app(book: Option<Book>, session: Session) -> App {
    let mut app = built_app(fixture_reader(), book, session);
    add_open_at_start(&mut app);
    app.update();
    app
}

/// The style the composed frame draws the first `glyph` in.
pub fn style_of_glyph(app: &App, glyph: &str) -> Option<Style> {
    composed_buffer(app)
        .content
        .iter()
        .find(|cell| cell.symbol() == glyph)
        .map(Cell::style)
}

/// Whether the first `glyph` the frame draws is drawn in `style`: with every
/// modifier it adds, and in its colour where it names one.
pub fn is_drawn_in(app: &App, glyph: &str, style: Style) -> bool {
    style_of_glyph(app, glyph).is_some_and(|drawn| {
        drawn.add_modifier.contains(style.add_modifier)
            && style.fg.is_none_or(|fg| drawn.fg == Some(fg))
    })
}

/// Whether the file picker stands.
pub fn is_opening(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut roots = world.query_filtered::<(), With<OpenOverlay>>();
    roots.iter(world).next().is_some()
}

/// Opens the paste box the way a reader does, by its key, and lets it
/// take the keyboard.
pub fn open_paste(app: &mut App) {
    press_key(app, character('P'));
    settle(app);
}

/// Imports `text` the way a reader does: the paste box, a paste, and the
/// chord that reads it.
pub fn read_text(app: &mut App, text: &str) {
    open_paste(app);
    send_paste(app, text);
    press_chord(app, character('s'));
}

/// A key under Shift: Shift's own key down, the key down and up under it,
/// then Shift up, ticking after each, as a chord holds Ctrl.
pub fn press_shifted(app: &mut App, key: Key) {
    press_under(app, Key::Shift, key);
}

/// Opens the first word of the list of saved words, and lets the focus land
/// on it.
pub fn open_saved_word(app: &mut App) {
    press_key(app, character('w'));
    settle(app);
    press_key(app, Key::Enter);
    settle(app);
    settle(app);
}

/// Opens the file picker and lets it take the keyboard.
pub fn open_overlay(app: &mut App) {
    press_key(app, character('o'));
    settle(app);
}

/// A directory under the temporary one holding one file, `name`, holding
/// `bytes`.
pub fn shelved_file(dir: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = temp_dir(dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let book = dir.join(name);
    std::fs::write(&book, bytes).expect("a temporary book");
    book
}

/// Takes away the directory [`shelved_file`] made.
pub fn clear_shelved(book: &Path) {
    if let Some(dir) = book.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Chooses `book` in the picker: the overlay opened on its files, the
/// whole path typed into the field, and Enter on the entry that leaves.
pub fn choose_file(app: &mut App, book: &Path) {
    open_overlay(app);
    assert_eq!(holder(app), Holder::Choosing, "the picker has no keyboard");
    send_paste(app, &book.display().to_string());
    press_key(app, Key::Enter);
    settle(app);
}
