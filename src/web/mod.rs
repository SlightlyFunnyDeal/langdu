//! The way in to a page of a browser, as `cli` is to a shell: what the page's
//! script starts the reader with, and hands it while it reads.

mod dictionaries;
mod voice;

use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::article::web::network;
use crate::client::files;
use crate::client::paths::config_dir;
use crate::client::settings::{self, CONFIG_FILE, Setting};
use crate::common::i18n::{self, Locale};
use crate::ui::{self, Canvas, Handed, TuiSettings, hand_over, run_page};

/// Puts back a file the browser kept from before, or one another tab wrote,
/// at `modified`, in milliseconds since 1970.
#[wasm_bindgen]
pub fn restore(path: &str, bytes: Vec<u8>, modified: f64) {
    files::restore(path, bytes, modified);
}

/// Lets go of a file another tab removed.
#[wasm_bindgen]
pub fn removed(path: &str) {
    files::dropped(path);
}

/// Starts the reader in the element called `reader`, drawn in `font` at `px`
/// to a line of text, in the language `tag` names and with `is_touch` laid
/// out for a finger until its reader says otherwise. It answers at once: the
/// browser's frames carry the reader on.
///
/// # Errors
///
/// Why it could not start, in the reader's language.
#[wasm_bindgen]
pub fn start(font: String, px: f32, tag: &str, is_touch: bool) -> Result<(), String> {
    let file = config_dir().join(CONFIG_FILE);
    if is_touch && !files::exists(&file) {
        settings::write(&file, &Setting::Touch(true))?;
    }
    let (settings, unread) = settings::read(&file);
    let system = Locale::from_tag(tag);
    i18n::set(settings.language.locale(system));
    let args = TuiSettings {
        book: None,
        settings,
        batch: None,
        no_cache: false,
        settings_file: Some(file),
        unread: unread
            .iter()
            .map(|why| why.message().into_owned())
            .collect(),
        system_locale: system,
    };
    run_page(&args, Canvas { font, px })
}

/// Opens a file the reader chose or dropped on the page.
#[wasm_bindgen]
pub fn open_file(name: &str, bytes: Vec<u8>) {
    let at = files::place_for(name, &bytes);
    hand_over(Handed::Chosen(at, bytes));
}

/// Opens the book the browser was asked for, or says that it is gone.
#[wasm_bindgen]
pub fn book_came(path: &str, bytes: Option<Vec<u8>>) {
    hand_over(bytes.map_or(Handed::NoBook, |bytes| Handed::Kept(path.into(), bytes)));
}

/// Says that the browser refused to keep a book, or else what a reader's small
/// files hold.
#[wasm_bindgen]
pub fn not_kept(is_book: bool) {
    hand_over(Handed::NotKept { is_book });
}

/// Hears what is at the address asked for under `number`.
#[wasm_bindgen]
pub fn page_came(number: u32, bytes: Vec<u8>, content_type: Option<String>) {
    network::came(number, bytes, content_type);
}

/// Hears that the address asked for under `number` was not read, and why
/// where the browser says.
#[wasm_bindgen]
pub fn page_refused(number: u32, why: Option<String>, is_offline: bool) {
    network::refused(number, why, is_offline);
}

/// Takes whether the browser asks for a light page, which `auto` follows.
#[wasm_bindgen]
pub fn see_light(is_light: bool) {
    hand_over(Handed::Light(is_light));
}

/// What the page last showed, as text, for a script that tries it out.
#[wasm_bindgen]
pub fn drawn() -> String {
    ui::drawn()
}
