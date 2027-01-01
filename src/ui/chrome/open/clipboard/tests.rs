//! A copied text read as a book, an address fetched, and what is said
//! when the clipboard has nothing to give.

use std::thread;

use bevy_app::App;

use super::{Clipboard, ClipboardRead};
use crate::ui::book::fetch::already;
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{fetching, headless_app, run_command, said, settle, until_gone};
use plurimus::testing::composed_frame;

fn opened_from(copied: fn() -> Result<String, String>) -> App {
    let mut app = headless_app();
    open_from(&mut app, copied);
    app
}

/// Runs the command over a clipboard giving `copied`, and waits for what
/// its thread reads to be settled.
fn open_from(app: &mut App, copied: fn() -> Result<String, String>) {
    app.insert_resource(Clipboard(copied));
    run_command(app, "clipboard-open");
    until_gone::<ClipboardRead>(app);
    settle(app);
}

/// A copied text is read as a pasted one.
#[test]
fn a_copied_text_is_read() {
    let app = opened_from(|| Ok("你好世界。".to_owned()));

    assert!(
        composed_frame(&app).contains("你好世界"),
        "{}",
        composed_frame(&app)
    );
}

/// A copied address, spaces and all, goes to be fetched as its article:
/// with a fetch already standing, it is refused as a second one is.
#[test]
fn a_copied_address_is_fetched() {
    let mut app = headless_app();
    let _answer = fetching(&mut app, "https://news.example/a");

    open_from(&mut app, || Ok("  https://news.example/b \n".to_owned()));

    assert_eq!(said(&app), Some(already().as_str()));
}

/// What never answers holds no frame, and running the command again reads
/// the clipboard afresh rather than waiting on it.
#[test]
fn a_read_that_never_ends_gives_way_to_the_next() {
    let mut app = headless_app();
    app.insert_resource(Clipboard(|| {
        loop {
            thread::park();
        }
    }));
    run_command(&mut app, "clipboard-open");
    settle(&mut app);
    assert!(app.world().contains_resource::<ClipboardRead>());

    open_from(&mut app, || Ok("你好世界。".to_owned()));

    let frame = composed_frame(&app);
    assert!(frame.contains("你好世界"), "{frame}");
}

/// A reader that dies without an answer is said, as one that fails is.
#[test]
fn a_read_that_dies_is_said() {
    let app = opened_from(|| panic!("the clipboard went away"));

    assert!(said(&app).is_some_and(|said| said.contains("中途停止")));
}

/// An empty clipboard and one that cannot be read are said, and open
/// nothing.
#[test]
fn nothing_to_give_is_said() {
    let empty = opened_from(|| Ok("  \n".to_owned()));
    assert!(said(&empty).is_some_and(|said| !said.is_empty()));
    assert_eq!(empty.world().resource::<Tasks>().running().count(), 0);

    let unreadable = opened_from(|| Err("no clipboard".to_owned()));
    assert!(said(&unreadable).is_some_and(|said| said.contains("no clipboard")));
}
