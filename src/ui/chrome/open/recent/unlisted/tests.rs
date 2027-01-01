//! A kept copy and the lists that name it: what `x` takes with a row, and
//! which copies are listed for want of one.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::client::fixtures::set_time;
use crate::client::kept::{Kept, open};
use crate::common::saved::{SavedWord, Words};
use crate::common::text::as_book;
use bevy_app::App;
use bevy_ecs::prelude::{Children, ResMut, With};
use bevy_ecs::system::RunSystemOnce;
use bevy_input::keyboard::Key;
use jiff::Timestamp;

use super::super::tests::open_recent;
use super::super::{RecentList, RecentRow};
use crate::ui::app::Session;
use crate::ui::book::kept::Copies;
use crate::ui::chrome::news::{Preparing, ReadLater};
use crate::ui::reading::saved::Saved;
use crate::ui::test_harness::{
    confirm, fixture_session, headless_session_app, reading, settle, temp_dir,
};
use plurimus::testing::{character, composed_frame, press_key};

const URL: &str = "https://news.example/a";

/// A session that keeps copies and places, its article at [`URL`] kept.
struct Keeping {
    dir: PathBuf,
    kept: Kept,
}

impl Keeping {
    fn new(named: &str) -> Self {
        let dir = temp_dir(named);
        let kept = Kept::at(dir.join("articles"));
        kept.keep_text(URL, "颱風來襲", "颱風今晚登陸。");
        std::fs::create_dir_all(dir.join("positions")).expect("the places");
        Self { dir, kept }
    }

    fn copy(&self) -> PathBuf {
        self.kept.find(URL).expect("kept")
    }

    /// A bookmark called `name` of what `origin` names, put down at `when`.
    fn bookmark(&self, name: &str, origin: &Path, when: SystemTime) -> PathBuf {
        let file = self.dir.join("positions").join(name);
        let said = format!("0 0\n{}\n颱風來襲\n", origin.display());
        std::fs::write(&file, said).expect("a bookmark");
        set_time(&file, when);
        file
    }

    fn session(&self) -> Session {
        Session {
            kept: Copies::new(Some(self.kept.clone())),
            ..fixture_session(Some(self.dir.join("positions")))
        }
    }
}

/// Saves the article kept for [`URL`] for later, the way its fetch does.
fn save_for_later(app: &mut App, keeping: &Keeping) {
    let book = open(&keeping.copy()).expect("a copy");
    let save = move |mut later: ResMut<ReadLater>, mut preparing: Preparing| {
        (later.save(URL, &book, &mut preparing, Timestamp::now())).expect("saved");
    };
    app.world_mut().run_system_once(save).expect("it runs");
}

/// A word saved from what `origin` names.
fn word_from(origin: &str) -> Saved {
    let mut words = Words::default();
    words.toggle(SavedWord {
        word: "颱風".to_owned(),
        sentence: "颱風今晚登陸。".to_owned(),
        book: "颱風來襲".to_owned(),
        chapter: String::new(),
        origin: origin.to_owned(),
        chapter_index: 0,
        offset: 0,
        saved_at: 0,
    });
    Saved::kept_in(words, None)
}

/// Opens the books read before and asks to take the first off, giving the
/// frame that asks, its spaces out.
fn ask_to_remove(app: &mut App) -> String {
    open_recent(app);
    press_key(app, character('x'));
    settle(app);
    composed_frame(app).replace([' ', '\n', '│'], "")
}

/// `x` on the article's row in `app`: its place goes, its copy stays, and
/// the question says so.
fn x_keeps_the_copy(keeping: &Keeping, place: &Path, mut app: App) {
    let asked = ask_to_remove(&mut app);
    confirm(&mut app);

    assert!(asked.contains("會保留"), "{asked}");
    assert!(!place.exists(), "the row would come back");
    assert!(keeping.copy().is_file());
}

#[test]
fn x_keeps_a_copy_saved_for_later() {
    let keeping = Keeping::new("named-later");
    let place = keeping.bookmark("0", Path::new(URL), SystemTime::now());
    let mut app = headless_session_app(None, keeping.session());
    save_for_later(&mut app, &keeping);

    x_keeps_the_copy(&keeping, &place, app);
}

#[test]
fn x_keeps_a_copy_a_word_was_saved_from() {
    let keeping = Keeping::new("named-word");
    let place = keeping.bookmark("0", Path::new(URL), SystemTime::now());
    let session = Session {
        saved: word_from(URL),
        ..keeping.session()
    };

    x_keeps_the_copy(&keeping, &place, headless_session_app(None, session));
}

/// The other row names the copy by its path, this one by its address.
#[test]
fn x_keeps_a_copy_another_row_names() {
    let keeping = Keeping::new("named-row");
    let place = keeping.bookmark("0", Path::new(URL), SystemTime::now());
    keeping.bookmark("1", &keeping.copy(), SystemTime::UNIX_EPOCH);

    let app = headless_session_app(None, keeping.session());
    x_keeps_the_copy(&keeping, &place, app);
}

/// An address and the same with a slash after it are two pages, each with a
/// place and a copy of its own, though a path takes them for one: the word
/// still names this one, and the other keeps its place.
#[test]
fn an_address_is_not_the_one_with_a_slash_after_it() {
    let keeping = Keeping::new("named-slash");
    let slashed = format!("{URL}/");
    (keeping.kept).keep_text(&slashed, "颱風遠離", "颱風已經遠離。");
    let place = keeping.bookmark("0", Path::new(URL), SystemTime::now());
    let other = keeping.bookmark("1", Path::new(&slashed), SystemTime::UNIX_EPOCH);
    let session = Session {
        saved: word_from(URL),
        ..keeping.session()
    };

    x_keeps_the_copy(&keeping, &place, headless_session_app(None, session));

    assert!(other.is_file(), "the other page's place went too");
}

/// A row taken off names nothing: with both rows gone, so is the copy.
#[test]
fn the_last_of_two_rows_takes_the_copy_they_named() {
    let keeping = Keeping::new("named-twice");
    let copy = keeping.copy();
    keeping.bookmark("0", Path::new(URL), SystemTime::now());
    keeping.bookmark("1", &copy, SystemTime::UNIX_EPOCH);
    let mut app = headless_session_app(None, keeping.session());
    open_recent(&mut app);

    for is_kept in [true, false] {
        press_key(&mut app, character('x'));
        confirm(&mut app);
        assert_eq!(copy.is_file(), is_kept);
    }
}

/// With nothing else naming it, the copy goes with its row.
#[test]
fn x_takes_a_copy_nothing_else_names() {
    let keeping = Keeping::new("named-nowhere");
    let copy = keeping.copy();
    keeping.bookmark("0", Path::new(URL), SystemTime::now());
    let mut app = headless_session_app(None, keeping.session());

    let asked = ask_to_remove(&mut app);
    confirm(&mut app);

    assert!(asked.contains("刪除保存的副本"), "{asked}");
    assert!(!copy.exists());
}

/// The origins the list of books read before shows, in order.
fn listed(app: &mut App) -> Vec<PathBuf> {
    open_recent(app);
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Children, With<RecentList>>();
    (lists.iter(world).flatten())
        .filter_map(|row| world.get::<RecentRow>(*row))
        .map(|row| row.origin.clone())
        .collect()
}

/// A paste whose bookmark is gone is listed under its title, after what has
/// one, opens as the copy it is, and goes with `x`.
#[test]
fn a_paste_no_list_names_is_listed_to_open_or_remove() {
    let keeping = Keeping::new("unlisted-paste");
    keeping.bookmark("0", Path::new(URL), SystemTime::UNIX_EPOCH);
    let paste = as_book("床前明月光".to_owned(), "床前明月光".to_owned());
    let copy = keeping.kept.keep_paste(&paste).expect("kept");

    let mut app = headless_session_app(None, keeping.session());
    assert_eq!(listed(&mut app), [PathBuf::from(URL), copy.clone()]);
    assert!(composed_frame(&app).contains("床 前 明 月 光"));
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert_eq!(reading(&app).document().text(), "床前明月光");

    std::fs::remove_dir_all(keeping.dir.join("positions")).expect("the cache cleared");
    keeping.kept.remove(&keeping.copy());
    let mut app = headless_session_app(None, keeping.session());
    ask_to_remove(&mut app);
    confirm(&mut app);
    assert!(!copy.exists());
}

/// A copy a word or the articles saved for later name is on a list already.
#[test]
fn a_copy_another_list_names_is_not_listed() {
    let keeping = Keeping::new("unlisted-named");
    let mut later = headless_session_app(None, keeping.session());
    save_for_later(&mut later, &keeping);
    let word = Session {
        saved: word_from(URL),
        ..keeping.session()
    };

    assert_eq!(listed(&mut later), [] as [PathBuf; 0]);
    let mut word = headless_session_app(None, word);
    assert_eq!(listed(&mut word), [] as [PathBuf; 0]);
}

/// A page goes by its address, so it can be fetched again; one its address
/// does not find goes by its path, and so does one that does not read, or
/// neither could be removed. What is no copy is not listed.
#[test]
fn a_page_is_listed_by_the_address_that_finds_it() {
    let keeping = Keeping::new("unlisted-page");
    let articles = keeping.dir.join("articles");
    let html = format!(r#"<title>颱風</title><link rel="canonical" href="{URL}">"#);
    keeping.kept.keep_page(URL, &html);
    let [moved, broken] = ["moved.html", "broken.html"].map(|name| articles.join(name));
    std::fs::copy(keeping.copy(), &moved).expect("a copy of the copy");
    std::fs::write(&broken, [0xff]).expect("written");
    std::fs::write(articles.join("0.partial"), "半").expect("written");

    let mut app = headless_session_app(None, keeping.session());
    let mut origins = listed(&mut app);
    origins.sort();

    let mut wanted = [PathBuf::from(URL), moved, broken];
    wanted.sort();
    assert_eq!(origins, wanted);
}
