//! The files a reader keeps, in a page of a browser: held in memory, where
//! every one can be read at once, with the browser's own store told of each
//! change through the page's script.
//!
//! A book is too large to hold beside every other, so the browser keeps the
//! ones opened under [`BOOKS`] and the page asks for the one it opens, which
//! is then [`hold`]'s.

use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use wasm_bindgen::prelude::wasm_bindgen;
use web_time::SystemTime;

use self::shelf::Shelf;

#[path = "shelf.rs"]
mod shelf;

/// What a file is called before it is finished.
pub(crate) const PARTIAL: &str = "partial";

/// Where the browser keeps the books opened, each in a folder named by what is
/// in it.
const BOOKS: &str = "books";

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Has the browser keep `bytes` at `path`, written at `modified`, in
    /// milliseconds since 1970.
    fn store(path: &str, bytes: &[u8], modified: f64);
    /// Has it let go of what it keeps at `path`, a file or a book.
    fn forget(path: &str, is_book: bool);
    /// Has it keep a book at `path`.
    #[wasm_bindgen(js_name = storeBook)]
    fn store_book(path: &str, bytes: &[u8]);
    /// Asks it for the book it keeps at `path`, which is answered with
    /// [`hold`] or [`none_came`].
    #[wasm_bindgen(js_name = askForBook)]
    fn ask_for_book(path: &str);
    /// Has it download `bytes` as a file called `name`.
    #[wasm_bindgen(js_name = saveOut)]
    fn download(name: &str, bytes: &[u8]);
    /// Opens the browser's own chooser.
    #[wasm_bindgen(js_name = chooseFile)]
    fn choose_file();
    /// Opens it for the files of a dictionary.
    #[wasm_bindgen(js_name = chooseDictionary)]
    fn open_chooser();
    /// Has the browser download what is at `url`, as from a link.
    #[wasm_bindgen(js_name = openOutside)]
    fn open_outside(url: &str);
    /// Has the page fetch the text a first visit starts on, and hand it over.
    #[wasm_bindgen(js_name = openFirstText)]
    fn fetch_first_text();
}

thread_local! {
    static SHELF: RefCell<Shelf> = const { RefCell::new(Shelf::new()) };
    /// Whether a book asked for is not yet here.
    static IS_AWAITING: Cell<bool> = const { Cell::new(false) };
}

/// Puts a file the browser kept, or another tab wrote, on the shelf.
pub(crate) fn restore(path: &str, bytes: Vec<u8>, modified: f64) {
    let modified = SystemTime::UNIX_EPOCH + Duration::from_millis(modified.max(0.0) as u64);
    SHELF.with_borrow_mut(|shelf| shelf.write(Path::new(path), &bytes, modified));
}

/// Takes a file another tab removed off the shelf.
pub(crate) fn dropped(path: &str) {
    SHELF.with_borrow_mut(|shelf| shelf.remove(Path::new(path)));
}

/// Notes that there is a file at `at` that is kept elsewhere, for what only
/// asks whether it is there.
pub(crate) fn note(at: &Path) {
    SHELF.with_borrow_mut(|shelf| shelf.write(at, &[], SystemTime::now()));
}

/// Holds `bytes` as the book at `at`, the one to be opened.
pub(crate) fn hold(at: PathBuf, bytes: Vec<u8>) {
    IS_AWAITING.set(false);
    SHELF.with_borrow_mut(|shelf| shelf.hold(at, bytes));
}

/// Has the browser keep the book held, which has turned out to be one.
pub(crate) fn keep_held() {
    SHELF.with_borrow(|shelf| {
        if let Some((at, bytes)) = shelf.held() {
            store_book(&at.to_string_lossy(), bytes);
        }
    });
}

/// Notes that the browser does not have the book asked for.
pub(crate) fn none_came() {
    IS_AWAITING.set(false);
}

/// Where the browser keeps a book called `name` with `bytes` in it.
pub(crate) fn place_for(name: &str, bytes: &[u8]) -> PathBuf {
    let name = Path::new(name).file_name().unwrap_or_default();
    let folder = crate::common::naming::named(crate::common::naming::fingerprint(&[bytes]));
    Path::new(BOOKS).join(folder).join(name)
}

/// Has the browser's own chooser open, whose file is then handed over.
pub(crate) fn choose() -> bool {
    choose_file();
    true
}

/// Has the browser's own chooser open for the files of a dictionary, whose
/// names are then handed over.
pub(crate) fn choose_dictionary() -> bool {
    open_chooser();
    true
}

/// Has the browser itself download what is at `url`, which the page may not
/// read.
pub(crate) fn download_outside(url: &str) {
    open_outside(url);
}

/// Has the page's own text to start on open once it comes.
pub(crate) fn open_first_text() -> bool {
    fetch_first_text();
    true
}

/// Asks the browser for the book at `at` where it is not held, answering
/// whether it did: it is opened once it comes.
pub(crate) fn asked_for(at: &Path) -> bool {
    let is_away = keeps_book(at) && !exists(at);
    if is_away {
        IS_AWAITING.set(true);
        ask_for_book(&at.to_string_lossy());
    }
    is_away
}

/// Whether a book asked for has yet to come.
pub(crate) fn is_awaiting_book() -> bool {
    IS_AWAITING.get()
}

/// Whether the book at `at` is one the browser keeps, as every one opened
/// here is.
pub(crate) fn keeps_book(at: &Path) -> bool {
    at.starts_with(BOOKS)
}

/// What the file at `at` is called to the reader: by its name alone, its
/// folder being none of theirs.
pub(crate) fn called(at: &Path) -> impl std::fmt::Display {
    at.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The file at `at`, whole.
///
/// # Errors
///
/// None is kept there: [`io::ErrorKind::NotFound`].
pub(crate) fn read(at: &Path) -> io::Result<Vec<u8>> {
    held(at).map(|bytes| bytes.to_vec())
}

fn held(at: &Path) -> io::Result<Arc<[u8]>> {
    SHELF.with_borrow(|shelf| shelf.read(at))
}

/// The text the file at `at` holds.
///
/// # Errors
///
/// As [`read`], or it is not UTF-8.
pub(crate) fn read_text(at: &Path) -> io::Result<String> {
    String::from_utf8(read(at)?).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// The same, there being no file here that may not be written back.
///
/// # Errors
///
/// As [`read_text`].
pub(crate) fn read_writable(at: &Path) -> io::Result<String> {
    read_text(at)
}

/// The file at `at`, to be read in part or in its own order.
///
/// # Errors
///
/// As [`read`].
pub(crate) fn open(at: &Path) -> io::Result<impl Read + Seek + Send + use<>> {
    held(at).map(Cursor::new)
}

/// Whether anything is at `at`.
pub(crate) fn exists(at: &Path) -> bool {
    held(at).is_ok()
}

/// When the file at `at` was last written, where it is kept.
pub(crate) fn modified(at: &Path) -> Option<SystemTime> {
    SHELF.with_borrow(|shelf| shelf.modified(at))
}

/// What is kept in the directory at `dir`.
pub(crate) fn list(dir: &Path) -> Vec<PathBuf> {
    SHELF.with_borrow(|shelf| shelf.list(dir))
}

/// `at` itself, there being no links here.
pub(crate) fn resolved(at: &Path) -> PathBuf {
    at.to_owned()
}

/// `at` as it is: there is no directory for it to be read from.
pub(crate) fn absolute(at: &Path) -> PathBuf {
    at.to_owned()
}

/// Takes the file at `at` away, or the browser's copy of a book.
///
/// # Errors
///
/// No file is there.
pub(crate) fn remove(at: &Path) -> io::Result<()> {
    if !SHELF.with_borrow_mut(|shelf| shelf.remove(at)) && !keeps_book(at) {
        return Err(io::ErrorKind::NotFound.into());
    }
    forget(&at.to_string_lossy(), keeps_book(at));
    Ok(())
}

/// Adds `bytes` to the end of the file at `at`, making it where there is
/// none.
///
/// # Errors
///
/// None here.
pub(crate) fn append(at: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut whole = read(at).unwrap_or_default();
    whole.extend_from_slice(bytes);
    write_whole(at, &whole)
}

/// Writes a file through [`write_whole`], answering whether it is there to
/// be read.
pub(crate) fn write_bytes(at: &Path, bytes: &[u8]) -> bool {
    write_whole(at, bytes).is_ok()
}

/// Writes a file as [`write_bytes`] does, a page having its files to itself.
pub(crate) fn write_shared(at: &Path, bytes: &[u8]) -> bool {
    write_bytes(at, bytes)
}

/// Writes `bytes` at `at`. A browser that refuses to keep them says so later,
/// to the page.
///
/// # Errors
///
/// None here.
pub(crate) fn write_whole(at: &Path, bytes: &[u8]) -> io::Result<()> {
    let now = SystemTime::now();
    SHELF.with_borrow_mut(|shelf| shelf.write(at, bytes, now));
    let since = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    store(&at.to_string_lossy(), bytes, since.as_millis() as f64);
    Ok(())
}

/// Downloads `bytes` as a file called as `at` is, wherever the browser puts
/// what it downloads.
///
/// # Errors
///
/// None here.
pub(crate) fn save_out(at: &Path, bytes: &[u8]) -> io::Result<()> {
    download(&called(at).to_string(), bytes);
    Ok(())
}
