//! What the command refuses, and what a fetch that answers leaves behind.

use std::sync::mpsc::Sender;

use crate::common::text::as_book;
use crate::reader::Book;
use bevy_app::{App, Update};
use bevy_ecs::prelude::{IntoScheduleConfigs, run_once};
use bevy_input::keyboard::Key;

use super::{Fallback, Fetching, already, failed, interrupted, not_a_url, opened, settle_fetch};
use crate::ui::book::opened::Opened;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::help::HelpRoot;
use crate::ui::chrome::open::Opening;
use crate::ui::chrome::settings::{SettingsRoot, show_settings};
use crate::ui::chrome::words::land_on_word;
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{
    fetching, has_quit, headless_app, is_open, is_opening, opened_title, read_text, run_command,
    said, settle,
};
use plurimus::testing::press_key;

const URL: &str = "https://news.example/typhoon";

/// The text being read before a page is opened over it.
const BEFORE: &str = "原本在讀的一句話。";

fn page() -> Book {
    as_book("颱風來襲".to_owned(), "颱風預計週三晚間登陸。".to_owned())
}

#[test]
fn a_line_naming_no_page_is_refused() {
    let mut app = headless_app();

    run_command(&mut app, "url-open");
    assert_eq!(said(&app), Some(not_a_url().as_str()));

    run_command(&mut app, "url-open books/三國演義.epub");
    assert_eq!(said(&app), Some(not_a_url().as_str()));
    assert!(app.world().get_resource::<Fetching>().is_none());
}

#[test]
fn a_second_page_is_refused_while_one_is_fetched() {
    let mut app = headless_app();
    let _says = fetching(&mut app, URL);

    run_command(&mut app, &format!("url-open {URL}"));

    assert_eq!(said(&app), Some(already().as_str()));
}

/// The page lands over the Open overlay it was named in, which closes
/// on the reader.
#[test]
fn a_fetched_page_replaces_the_book_and_is_announced() {
    let mut app = headless_app();
    read_text(&mut app, BEFORE);
    run_command(&mut app, "book-open");
    settle(&mut app);
    assert!(is_opening(&mut app));
    let says = fetching(&mut app, URL);

    says.send(Ok(page())).expect("the fetch is listening");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風來襲");
    assert_eq!(said(&app), Some(opened("颱風來襲").as_str()));
    assert!(!is_opening(&mut app), "the overlay stayed");
    assert!(app.world().get_resource::<Fetching>().is_none());
}

#[test]
fn a_page_that_would_not_open_leaves_the_book_being_read() {
    let mut app = headless_app();
    read_text(&mut app, BEFORE);
    let says = fetching(&mut app, URL);

    says.send(Err("http status: 403".to_owned()))
        .expect("the fetch is listening");
    settle(&mut app);

    assert_eq!(
        app.world().resource::<Opened>().book().chapters[0].text,
        BEFORE
    );
    assert_eq!(said(&app), Some(failed("http status: 403").as_str()));
    assert!(app.world().get_resource::<Fetching>().is_none());
}

#[test]
fn a_fetch_that_ends_without_a_word_says_so() {
    let mut app = headless_app();
    drop(fetching(&mut app, URL));

    settle(&mut app);

    assert_eq!(said(&app), Some(interrupted().as_str()));
    assert!(app.world().get_resource::<Fetching>().is_none());
}

#[test]
fn a_fetch_still_running_is_left_running() {
    let mut app = headless_app();
    let _says = fetching(&mut app, URL);

    settle(&mut app);

    assert!(app.world().get_resource::<Fetching>().is_some());
}

/// An export is named beside the file a book came from, so a page opened
/// over a book read from a file must not be named after that file.
#[test]
fn a_page_opened_over_a_file_lets_go_of_the_file() {
    let mut app = headless_app();
    let from_file = Opened::opened_at(page(), 0).read_from(Some("/books/小說.epub".into()));
    app.world_mut().insert_resource(from_file);
    let says = fetching(&mut app, URL);

    says.send(Ok(page())).expect("the fetch is listening");
    settle(&mut app);

    assert_eq!(app.world().resource::<Opened>().source(), None);
}

/// Leaving stops a fetch under way, so quitting asks first, and only the
/// answer quits.
#[test]
fn quitting_mid_fetch_asks_and_confirming_quits() {
    let mut app = headless_app();
    let _says = fetching(&mut app, URL);

    run_command(&mut app, "quit");
    settle(&mut app);
    assert!(!has_quit(&app), "it quit without asking");
    assert!(app.world().resource::<Confirm>().is_asking());

    press_key(&mut app, Key::Escape);
    assert!(!has_quit(&app), "cancelling quit");

    run_command(&mut app, "quit");
    settle(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(has_quit(&app), "confirming did not quit");
}

/// A page landing takes the reader to it out of the settings it was
/// waited on in, but leaves standing what was opened over them since: the
/// help is a reader's to close.
#[test]
fn a_page_landing_closes_the_settings_and_leaves_the_help() {
    let mut app = headless_app();
    let says = fetching(&mut app, URL);
    run_command(&mut app, "settings-open");
    run_command(&mut app, "help-open");
    settle(&mut app);

    says.send(Ok(page())).expect("the fetch is listening");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風來襲");
    assert!(!is_open::<SettingsRoot>(&mut app), "the settings stayed");
    assert!(is_open::<HelpRoot>(&mut app), "the help was closed");
}

/// A book that opens in the frame the settings are first shown closes them
/// before their rows are ticked, not between the two, which ends the app.
#[test]
fn a_book_opening_as_the_settings_do_closes_them() {
    let mut app = headless_app();
    let open_page = |mut opening: Opening| opening.open(page(), None);
    app.add_systems(
        Update,
        open_page
            .run_if(run_once)
            .after(settle_fetch)
            .before(land_on_word)
            .before_ignore_deferred(show_settings),
    );

    run_command(&mut app, "settings-open");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風來襲");
    assert!(!is_open::<SettingsRoot>(&mut app), "the settings stayed");
}

/// A fetch standing in flight that reads its feed's text should the page
/// not be readable.
fn fetching_with_fallback(app: &mut App) -> Sender<Result<Book, String>> {
    let world = app.world_mut();
    let (fetching, says) = Fetching::standing(URL, &mut world.resource_mut::<Tasks>());
    world.insert_resource(fetching.with_fallback(Fallback {
        title: "颱風遠離".to_owned(),
        text: "颱風已經遠離臺灣。".to_owned(),
    }));
    says
}

/// A page that cannot be read opens as the text its feed carried for it,
/// saying why the page could not.
#[test]
fn a_page_that_cannot_be_read_opens_as_its_feed_gave_it() {
    let mut app = headless_app();
    let says = fetching_with_fallback(&mut app);

    says.send(Err("403".to_owned())).expect("the fetch listens");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風遠離");
    assert!(said(&app).is_some_and(|said| said.contains("403") && said.contains("颱風遠離")));
}

/// A page that opens is read as itself, whatever its feed carried.
#[test]
fn a_page_that_opens_reads_as_itself_beside_a_fallback() {
    let mut app = headless_app();
    let says = fetching_with_fallback(&mut app);

    says.send(Ok(page())).expect("the fetch listens");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風來襲");
}

/// A fetch whose thread ends without a word falls back too, saying it was
/// interrupted.
#[test]
fn a_fetch_ending_without_a_word_falls_back_too() {
    let mut app = headless_app();
    drop(fetching_with_fallback(&mut app));

    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風遠離");
    assert!(said(&app).is_some_and(|said| said.contains(&interrupted())));
}
