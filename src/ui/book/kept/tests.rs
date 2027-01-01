//! A session keeping copies: a paste kept and opened again from the books
//! read before, a kept address opened with no fetch, and a page read from
//! its feed kept as that page.

use std::path::PathBuf;

use crate::client::article::article;
use crate::client::fixtures::png;
use crate::client::kept::{Kept, open};
use crate::client::settings::Setting;
use crate::common::naming::{book_name, named};
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::Copies;
use crate::ui::app::Session;
use crate::ui::book::fetch::{Fallback, Fetching};
use crate::ui::book::opened::Opened;
use crate::ui::chrome::news::NewsReach;
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{
    change_setting, choose_file, clear_shelved, confirm, fixture_session, headless_session_app,
    open_overlay, read_text, reading, run_command, said, settle, shelved_file, temp_dir,
    until_gone,
};
use plurimus::testing::{character, composed_frame, press_key};

const URL: &str = "https://news.example/a?uid=3&pid=7";

/// A page whose article readability finds.
fn page_html() -> String {
    let paragraph = "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p>";
    format!(
        "<html lang=\"zh-Hant\"><head><title>颱風來襲</title></head><body><article>{}</article></body></html>",
        paragraph.repeat(4)
    )
}

/// Where the picture of [`pictured_page`] is.
pub const PICTURE: &str = "https://news.example/wave.png";

/// The same page with a picture in it, and the picture.
pub fn pictured_page() -> (String, Vec<u8>) {
    let picture = format!("<p><img src=\"{PICTURE}\"></p></article>");
    (page_html().replace("</article>", &picture), png(400, 300))
}

/// An app keeping copies under `kept` and its places under `positions`.
fn keeping(kept: &Kept, positions: Option<PathBuf>) -> App {
    let session = Session {
        kept: Copies::new(Some(kept.clone())),
        ..fixture_session(positions)
    };
    headless_session_app(None, session)
}

fn opened(app: &App) -> &Opened {
    app.world().resource::<Opened>()
}

/// A paste is titled by its first line and kept, so the next session lists
/// it under that title and opens it again as the same book.
#[test]
fn a_paste_is_kept_and_opens_again_from_the_books_read_before() {
    let dir = temp_dir("kept-paste-session");
    let kept = Kept::at(dir.join("articles"));
    let positions = Some(dir.join("positions"));
    let text = "  \n床前明月光\n疑是地上霜。";
    let mut first = keeping(&kept, positions.clone());
    read_text(&mut first, text);
    settle(&mut first);
    assert_eq!(opened(&first).book().title, "床前明月光");
    let name = book_name(opened(&first).book());
    assert_eq!(
        opened(&first).source(),
        None,
        "an export would be written among the copies"
    );

    let mut app = keeping(&kept, positions);
    press_key(&mut app, character('r'));
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("床 前 明 月 光"), "{frame}");
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(reading(&app).document().text(), text);
    assert_eq!(book_name(opened(&app).book()), name);
}

/// The file picker opens where a reader's own files are, never among the
/// copies a paste was kept in.
#[test]
fn the_picker_does_not_open_among_the_copies() {
    let dir = temp_dir("kept-picker");
    let kept = Kept::at(dir.join("articles"));
    let positions = Some(dir.join("positions"));
    let mut first = keeping(&kept, positions.clone());
    read_text(&mut first, "一段文字");
    settle(&mut first);
    let copy = std::fs::read_dir(dir.join("articles"))
        .expect("the copies")
        .flatten()
        .next()
        .expect("a copy")
        .file_name()
        .to_string_lossy()
        .chars()
        .take(8)
        .collect::<String>();

    let mut app = keeping(&kept, positions);
    open_overlay(&mut app);

    let frame = composed_frame(&app).replace(' ', "");
    assert!(!frame.contains(&copy), "{frame}");
}

/// An address kept opens its copy at once: nothing is fetched, and no
/// fetch is listed.
#[test]
fn a_kept_address_opens_its_copy_without_fetching() {
    let kept = Kept::at(temp_dir("kept-address"));
    let page = article(&page_html(), URL).expect("an article");
    kept.keep_page(URL, &page.html);
    let mut app = keeping(&kept, None);

    run_command(&mut app, &format!("url-open {URL}"));
    settle(&mut app);

    assert_eq!(book_name(opened(&app).book()), book_name(&page.book));
    assert!(app.world().get_resource::<Fetching>().is_none());
    assert_eq!(app.world().resource::<Tasks>().rows().count(), 0);
    assert!(said(&app).is_some_and(|said| said.contains("颱風來襲")));
}

/// A page read from its feed's text is kept as that page, so it opens as
/// the same text again.
#[test]
fn a_page_read_from_its_feed_is_kept_as_that_page() {
    let kept = Kept::at(temp_dir("kept-fallback"));
    let mut app = keeping(&kept, None);
    let world = app.world_mut();
    let (fetching, says) = Fetching::standing(URL, &mut world.resource_mut::<Tasks>());
    world.insert_resource(fetching.with_fallback(Fallback {
        title: "颱風遠離".to_owned(),
        text: "颱風已經遠離臺灣。".to_owned(),
    }));

    says.send(Err("403".to_owned())).expect("the fetch listens");
    settle(&mut app);

    let copy = kept.find(URL).expect("kept");
    let again = open(&copy).expect("a copy");
    assert_eq!(book_name(&again), book_name(opened(&app).book()));
}

fn copies_in(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| entries.flatten().count())
}

/// `x` asks, then takes a paste off the books read before, its bookmark
/// and its copy with it.
#[test]
fn x_takes_a_kept_paste_off_with_its_copy() {
    let dir = temp_dir("kept-remove-paste");
    let kept = Kept::at(dir.join("articles"));
    let positions = Some(dir.join("positions"));
    let mut first = keeping(&kept, positions.clone());
    read_text(&mut first, "床前明月光\n疑是地上霜。");
    settle(&mut first);
    assert_eq!(copies_in(&dir.join("articles")), 1);
    let bookmarks = copies_in(&dir.join("positions"));

    let mut app = keeping(&kept, positions);
    press_key(&mut app, character('r'));
    settle(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert_eq!(copies_in(&dir.join("articles")), 0);
    assert_eq!(copies_in(&dir.join("positions")), bookmarks - 1);
    assert!(said(&app).is_some_and(|said| said.contains("床前明月光")));
    let world = app.world_mut();
    let rows = world
        .query_filtered::<(), bevy_ecs::prelude::With<crate::ui::chrome::open::RecentRow>>()
        .iter(world)
        .count();
    assert_eq!(rows, 0, "the row stayed");
}

/// A reader's own file is only forgotten: the file stays where it was.
#[test]
fn x_forgets_a_file_and_leaves_it_where_it_is() {
    let book = shelved_file("kept-remove-file", "短文.txt", "你好世界。".as_bytes());
    let dir = temp_dir("kept-remove-file-session");
    let kept = Kept::at(dir.join("articles"));
    let positions = Some(dir.join("positions"));
    let mut first = keeping(&kept, positions.clone());
    choose_file(&mut first, &book);
    settle(&mut first);

    let mut app = keeping(&kept, positions);
    press_key(&mut app, character('r'));
    settle(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert!(book.exists(), "the reader's file was deleted");
    assert_eq!(copies_in(&dir.join("positions")), 0);
    clear_shelved(&book);
}

/// The book being read cannot be taken off: its bookmark would only be
/// written again on leaving it.
#[test]
fn x_refuses_the_book_being_read() {
    let dir = temp_dir("kept-remove-open");
    let kept = Kept::at(dir.join("articles"));
    let mut app = keeping(&kept, Some(dir.join("positions")));
    read_text(&mut app, "床前明月光");
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    read_text(&mut app, "疑是地上霜");
    settle(&mut app);

    press_key(&mut app, character('r'));
    settle(&mut app);
    press_key(&mut app, character('x'));
    settle(&mut app);

    assert_eq!(said(&app), Some("這是正在讀的書"));
    assert_eq!(copies_in(&dir.join("articles")), 2);
}

/// Only a web article is fetched again.
#[test]
fn refreshing_a_paste_is_refused() {
    let mut app = keeping(&Kept::at(temp_dir("kept-refresh-paste")), None);
    read_text(&mut app, "床前明月光");

    run_command(&mut app, "article-refresh");
    settle(&mut app);

    assert_eq!(said(&app), Some("這不是可以重新取得的網頁文章"));
}

/// A page not kept is fetched through what the session reaches, opened, and
/// kept for the next time it is named.
#[test]
fn a_page_fetched_is_opened_and_kept() {
    let kept = Kept::at(temp_dir("kept-fetched"));
    let mut app = keeping(&kept, None);
    app.insert_resource(NewsReach::canned(&[(URL, &page_html())]));

    run_command(&mut app, &format!("url-open {URL}"));
    until_gone::<Fetching>(&mut app);

    assert_eq!(opened(&app).book().title, "颱風來襲");
    assert!(kept.find(URL).is_some(), "no copy was kept");
}

/// A page's pictures come with it, and are in its copy, where pictures are
/// shown at all.
#[test]
fn a_pages_pictures_are_fetched_where_they_are_shown() {
    let (html, picture) = pictured_page();
    for (is_shown, come) in [(true, 1), (false, 0)] {
        let kept = Kept::at(temp_dir("kept-pictured"));
        let mut app = keeping(&kept, None);
        change_setting(&mut app, &Setting::Pictures(is_shown));
        app.insert_resource(NewsReach::canned(&[
            (URL, html.as_bytes()),
            (PICTURE, &picture),
        ]));

        run_command(&mut app, &format!("url-open {URL}"));
        until_gone::<Fetching>(&mut app);

        assert_eq!(opened(&app).book().images.len(), come, "{is_shown}");
        let copy = open(&kept.find(URL).expect("a copy")).expect("it reads");
        assert_eq!(copy.images.len(), come, "{is_shown}");
    }
}

/// A page fetched again that does not read leaves its copy as it was.
#[test]
fn a_refresh_that_fails_leaves_the_copy() {
    let url = "http://127.0.0.1:9/a";
    let kept = Kept::at(temp_dir("kept-refresh-fails"));
    let page = article(&page_html(), url).expect("an article");
    kept.keep_page(url, &page.html);
    let mut app = keeping(&kept, None);
    run_command(&mut app, &format!("url-open {url}"));
    settle(&mut app);

    run_command(&mut app, "article-refresh");
    until_gone::<Fetching>(&mut app);

    let copy = kept.find(url).expect("still kept");
    assert_eq!(
        book_name(&open(&copy).expect("a copy")),
        book_name(&page.book)
    );
}

/// A refresh says whether the article changed, be it one character past
/// what a book is named by.
#[test]
fn a_refresh_says_whether_the_article_changed() {
    let article = |text: String| crate::common::text::as_book("颱風".to_owned(), text);
    let was = article("風".repeat(300));
    let corrected = article("風".repeat(299) + "雨");
    assert_eq!(book_name(&was), book_name(&corrected));
    for (answer, changed) in [
        (was.clone(), false),
        (article("改寫了。".to_owned()), true),
        (corrected, true),
    ] {
        let mut app = keeping(&Kept::at(temp_dir("kept-refresh-says")), None);
        let world = app.world_mut();
        let (fetching, says) = Fetching::standing(URL, &mut world.resource_mut::<Tasks>());
        world.insert_resource(fetching.refreshing(was.clone()));

        says.send(Ok(answer)).expect("the fetch listens");
        settle(&mut app);

        let said = said(&app).expect("said").to_owned();
        assert_eq!(!said.contains("沒有變動"), changed, "{said}");
        assert!(said.contains("已重新取得"), "{said}");
    }
}

/// A refresh that changes the article forgets the place kept in its old
/// text, so the books read before list the address once, by its new text;
/// one that does not keeps it.
#[test]
fn a_changed_refresh_forgets_the_old_place() {
    let page = article(&page_html(), URL).expect("an article");
    let was = book_name(&page.book);
    for (answer, changed) in [
        (page.book.clone(), false),
        (
            crate::common::text::as_book("颱風".to_owned(), "改寫了。".to_owned()),
            true,
        ),
    ] {
        let dir = temp_dir("kept-refresh-forgets");
        let positions = dir.join("positions");
        std::fs::create_dir_all(&positions).expect("the positions");
        let old = positions.join(named(was));
        std::fs::write(&old, format!("0 0\n{URL}\n颱風來襲\n")).expect("the old place");
        let mut app = keeping(&Kept::at(dir.join("articles")), Some(positions.clone()));
        let world = app.world_mut();
        let (fetching, says) = Fetching::standing(URL, &mut world.resource_mut::<Tasks>());
        world.insert_resource(fetching.refreshing(page.book.clone()));

        let now = positions.join(named(book_name(&answer)));
        says.send(Ok(answer)).expect("the fetch listens");
        settle(&mut app);

        assert_eq!(old.exists(), !changed, "changed: {changed}");
        let naming = std::fs::read_dir(&positions)
            .expect("the positions")
            .flatten()
            .filter(|file| {
                std::fs::read_to_string(file.path())
                    .is_ok_and(|read| read.lines().nth(1) == Some(URL))
            })
            .count();
        assert_eq!(naming, 1, "changed: {changed}");
        assert!(now.exists(), "changed: {changed}");
    }
}

/// A first line holding a tab names the paste as its copy keeps it, so it
/// opens again as the same book.
#[test]
fn a_paste_with_a_tab_in_its_first_line_opens_again_as_itself() {
    let dir = temp_dir("kept-paste-tab");
    let kept = Kept::at(dir.join("articles"));
    let mut app = keeping(&kept, None);

    read_text(&mut app, "床前\t明月光\n疑是地上霜。");
    settle(&mut app);

    let name = book_name(opened(&app).book());
    let copy = std::fs::read_dir(dir.join("articles"))
        .expect("the copies")
        .flatten()
        .next()
        .expect("a copy")
        .path();
    assert_eq!(book_name(&open(&copy).expect("a copy")), name);
}

/// A kept copy a session is started on is no file of the reader's, so an
/// export is not written beside it; a file of their own is.
#[test]
fn a_session_started_on_a_copy_has_no_file_of_the_readers() {
    let dir = temp_dir("kept-start");
    let kept = Kept::at(dir.join("articles"));
    let book = crate::common::text::as_book("床前明月光".to_owned(), "床前明月光".to_owned());
    let copy = kept.keep_paste(&book).expect("kept");
    let own = dir.join("短文.txt");

    for (origin, source) in [(copy, None), (own.clone(), Some(own))] {
        let session = Session {
            origin: Some(origin),
            kept: Copies::new(Some(kept.clone())),
            ..fixture_session(None)
        };
        let app = headless_session_app(Some(book.clone()), session);

        assert_eq!(opened(&app).source(), source.as_deref());
    }
}
