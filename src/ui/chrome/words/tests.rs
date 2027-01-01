//! The list of saved words: what it shows, and what each key does to it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::client::fixtures::{fixture_spoken, fixture_tone, temp_dir};
use crate::client::shelf::Shelved;
use crate::dictionary::{CEDICT, Dictionary};
use crate::reader::Reader;
use bevy_app::App;
use bevy_input::keyboard::Key;
use rust_i18n::t;

use super::WordsRoot;
use super::opening::WordPlace;
use crate::ui::book::position::Bookmarks;
use crate::ui::chrome::keys::Holder;
use crate::ui::reading::saved::Saved;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    choose_file, clear_shelved, double_click_at, fetching, fixture_session, focused_span,
    headless_app, headless_app_over, holder, is_open, open_saved_word, read_text, run_command,
    said, settle, shelved_file, touch_on,
};
use crate::ui::voice::cache::ClipCache;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

/// The frame with the gap ratatui leaves after a wide glyph closed up, so
/// a word reads as it is written.
fn frame(app: &App) -> String {
    composed_frame(app)
        .chars()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| !(pair[1] == ' ' && !pair[0].is_ascii() && pair[0] != '·'))
        .map(|pair| pair[1])
        .collect()
}

/// 今天 saved, then 你好 from the second sentence, and the list open.
fn listed() -> App {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character('s'));
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key(&mut app, character('s'));
    press_key(&mut app, character('w'));
    settle(&mut app);
    settle(&mut app);
    app
}

fn saved(app: &App) -> Vec<&str> {
    let words = app.world().resource::<Saved>().words().saved();
    words.iter().map(|word| word.word.as_str()).collect()
}

#[test]
fn w_lists_the_saved_words_newest_first_with_the_sentence_of_the_one_in_hand() {
    let mut app = listed();

    assert!(is_open::<WordsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Words);
    let shown = frame(&app);
    let rows = composed_frame(&app);
    let row_reading = |reading: &str| rows.lines().position(|row| row.contains(reading));
    let (newest, oldest) = (row_reading("hǎo"), row_reading("jīn tiān"));
    assert!(
        newest.is_some() && newest < oldest,
        "the newest is not first:\n{shown}"
    );
    assert!(
        shown.contains("(2)") || shown.contains("（2）"),
        "no count:\n{shown}"
    );
    assert!(
        shown.contains("你好世界。"),
        "no sentence under the list:\n{shown}"
    );

    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);

    let shown = frame(&app);
    assert!(
        shown.contains("今天天氣很好。"),
        "the sentence did not follow:\n{shown}"
    );
}

#[test]
fn a_row_says_how_its_word_is_read() {
    let app = listed();

    assert!(
        composed_frame(&app).contains("jīn tiān"),
        "{}",
        composed_frame(&app)
    );
}

#[test]
fn x_takes_the_word_in_hand_off_the_list() {
    let mut app = listed();

    press_key(&mut app, character('x'));
    settle(&mut app);

    assert_eq!(saved(&app), ["今天"]);
    assert!(is_open::<WordsRoot>(&mut app), "removing closed the list");
    let shown = frame(&app);
    assert!(
        shown.contains("(1)") || shown.contains("（1）"),
        "the count stayed:\n{shown}"
    );
}

#[test]
fn escape_closes_the_list() {
    let mut app = listed();

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_open::<WordsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Reader);
}

#[test]
fn an_empty_list_says_so_and_exports_nothing() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character('w'));
    settle(&mut app);
    settle(&mut app);
    assert!(is_open::<WordsRoot>(&mut app));

    let to = temp_dir("words-empty").join("out.tsv");
    run_command(&mut app, &format!("words-export {}", to.display()));

    assert!(!to.exists());
}

/// The export from the list: the file Anki reads, and the audio of the
/// one sentence the voice has spoken beside it.
#[test]
fn e_writes_the_words_and_the_audio_of_what_was_spoken() {
    let dir = temp_dir("words-ui-export");
    let to = dir.join("words.tsv");
    let mut app = listed();
    let spoken = fixture_spoken(&fixture_tone(2400, 0.25));
    let mut clips = app.world_mut().resource_mut::<ClipCache>();
    clips.insert("今天天氣很好。".to_owned(), spoken);

    run_command(&mut app, &format!("words-export {}", to.display()));

    let file = std::fs::read_to_string(&to).expect("the file is written");
    let rows: Vec<&str> = file.lines().filter(|line| !line.starts_with('#')).collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("今天\tjīn tiān\t"), "{}", rows[0]);
    assert!(rows[0].contains("<b>今天</b>天氣很好。"), "{}", rows[0]);
    assert!(rows[0].contains("[sound:langdu-"), "{}", rows[0]);
    assert!(!rows[1].contains("[sound:"), "{}", rows[1]);
    let media = dir.join("words-media");
    assert_eq!(
        std::fs::read_dir(&media).expect("the audio folder").count(),
        1
    );
    let told = said(&app).expect("the reader is told");
    assert!(told.contains("words-media"), "{told}");
    assert!(
        told.contains("2 個詞中有 1 個"),
        "how many have audio: {told}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_export_with_no_audio_says_so() {
    let dir = temp_dir("words-ui-silent");
    let mut app = listed();

    run_command(
        &mut app,
        &format!("words-export {}", dir.join("words.tsv").display()),
    );

    assert_eq!(said(&app), Some(&*t!("words.exported-no-audio")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A word read several ways is exported with each entry under its own
/// reading, as a card shows it, rather than as one run of senses.
#[test]
fn a_word_read_several_ways_is_exported_under_each_reading() {
    let dir = temp_dir("words-ui-readings");
    let to = dir.join("words.tsv");
    let cedict = "了 了 [le5] /completed/\n了 了 [liao3] /to finish/\n";
    let reader = Reader::load(cedict.as_bytes()).expect("the test dictionary");
    let mut app = headless_app_over(Arc::new(reader), None, fixture_session(None));
    read_text(&mut app, "了。");
    press_key(&mut app, character('s'));

    run_command(&mut app, &format!("words-export {}", to.display()));

    let file = std::fs::read_to_string(&to).expect("the file is written");
    let row = file.lines().last().expect("a row");
    assert!(row.contains("\tle<br>"), "{row}");
    assert!(row.contains("<br>liǎo<br>"), "{row}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dictionary moved up the list is the one a saved word is read by, in
/// its row and in the export, though the reader is not built again.
#[test]
fn a_saved_word_is_read_by_the_dictionary_moved_first() {
    let row = |name: &str| Shelved {
        name: name.to_owned(),
        file: Some(format!("{name}.ldict")),
        is_enabled: true,
        fetched: None,
    };
    let arrivals = [
        ("好 好 [hao3] /good/\n", CEDICT),
        ("垃圾 垃圾 [la1 ji1] /trash/\n", "現漢"),
        ("垃圾 垃圾 [le4 se4] /garbage/\n", "國語"),
    ]
    .map(|(text, name)| Dictionary::from_cedict(text.as_bytes(), name).expect("it parses"));
    let reader = Reader::gathered(0, true, arrivals.into_iter().enumerate());
    let dir = temp_dir("words-ui-moved");
    let mut session = fixture_session(None);
    let listed = vec![Shelved::cedict(true), row("現漢"), row("國語")];
    session.preferences.reshelve(listed).expect("kept");
    let reader = Arc::new(reader.expect("CC-CEDICT arrived"));
    let mut app = headless_app_over(reader, None, session);
    read_text(&mut app, "垃圾。");
    press_key(&mut app, character('s'));
    press_key(&mut app, character('w'));
    settle(&mut app);
    settle(&mut app);
    let list = composed_frame(&app);
    assert!(list.contains("lā jī  1. trash"), "{list}");

    let moved = vec![Shelved::cedict(true), row("國語"), row("現漢")];
    let mut preferences = app.world_mut().resource_mut::<Preferences>();
    preferences.reshelve(moved).expect("kept");
    settle(&mut app);
    let list = composed_frame(&app);
    assert!(list.contains("lè sè  1. garbage"), "{list}");

    let to = dir.join("words.tsv");
    run_command(&mut app, &format!("words-export {}", to.display()));
    let file = std::fs::read_to_string(&to).expect("the file is written");
    let row = file.lines().last().expect("a row");
    assert!(row.contains("lè sè") && row.contains("garbage"), "{row}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A text file of `text` in a folder of its own named `name`.
fn text_file(name: &str, text: &str) -> PathBuf {
    shelved_file(name, "book.txt", text.as_bytes())
}

/// The book at `path` open, the word starting its second sentence saved,
/// and the focus back at the start.
fn saved_from(path: &Path) -> App {
    let mut app = headless_app();
    choose_file(&mut app, path);
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key(&mut app, character('s'));
    press_key_with(
        &mut app,
        Key::ArrowLeft,
        KeyModifiers::none().with_alt(true),
    );
    app
}

fn saved_offset(app: &App) -> usize {
    app.world().resource::<Saved>().words().saved()[0].offset
}

fn focus_start(app: &App) -> Option<usize> {
    focused_span(app).map(|span| span.start)
}

/// Enter on a word of the book open lands on the word, the list put away.
#[test]
fn enter_lands_on_a_word_of_the_open_book() {
    let path = text_file("words-open-here", TWO_SENTENCES);
    let mut app = saved_from(&path);
    assert_ne!(focus_start(&app), Some(saved_offset(&app)));

    open_saved_word(&mut app);

    assert!(!is_open::<WordsRoot>(&mut app));
    assert_eq!(focus_start(&app), Some(saved_offset(&app)));
    clear_shelved(&path);
}

/// Enter on a word of another book opens that book, at the word.
#[test]
fn enter_opens_another_book_at_the_word() {
    let first = text_file("words-open-first", TWO_SENTENCES);
    let mut app = saved_from(&first);
    let other = text_file("words-open-other", "我們讀書。他說話。");
    choose_file(&mut app, &other);

    open_saved_word(&mut app);

    let open = app
        .world()
        .resource::<Bookmarks>()
        .origin()
        .map(Path::to_owned);
    assert_eq!(open, Some(first.clone()));
    assert_eq!(focus_start(&app), Some(saved_offset(&app)));
    clear_shelved(&first);
    clear_shelved(&other);
}

/// A word whose file is gone leaves the list standing, and says why.
#[test]
fn enter_on_a_word_whose_file_is_gone_keeps_the_list() {
    let first = text_file("words-open-gone", TWO_SENTENCES);
    let mut app = saved_from(&first);
    let other = text_file("words-open-instead", "我們讀書。他說話。");
    choose_file(&mut app, &other);
    clear_shelved(&first);

    open_saved_word(&mut app);

    assert!(is_open::<WordsRoot>(&mut app));
    assert!(said(&app).is_some(), "nothing said why");
    let open = app
        .world()
        .resource::<Bookmarks>()
        .origin()
        .map(Path::to_owned);
    assert_eq!(open, Some(other.clone()));
    clear_shelved(&other);
}

/// A word saved from a text nothing kept has nowhere to open, and says so.
#[test]
fn enter_on_a_word_from_an_unkept_text_is_refused() {
    let mut app = listed();

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(is_open::<WordsRoot>(&mut app));
    assert!(
        said(&app).is_some_and(|said| said.contains("沒有保存")),
        "{:?}",
        said(&app)
    );
}

/// Where the row reading `reading` is drawn.
fn row_of(app: &App, reading: &str) -> (u16, u16) {
    let rows = composed_frame(app);
    let (y, row) = (rows.lines().enumerate())
        .find(|(_, row)| row.contains(reading))
        .expect("the word is listed");
    let x = row[..row.find(reading).expect("on the row")]
        .chars()
        .count();
    (x as u16, y as u16)
}

/// A second click on the word in hand opens it, as Enter does.
#[test]
fn a_double_click_opens_the_word() {
    let path = text_file("words-open-click", TWO_SENTENCES);
    let mut app = saved_from(&path);
    press_key(&mut app, character('w'));
    settle(&mut app);
    settle(&mut app);
    let (x, y) = row_of(&app, "nǐ hǎo");

    double_click_at(&mut app, x, y);
    settle(&mut app);
    settle(&mut app);

    assert!(!is_open::<WordsRoot>(&mut app));
    assert_eq!(focus_start(&app), Some(saved_offset(&app)));
    clear_shelved(&path);
}

/// A finger's first tap opens the word it lands on, not the one in hand.
#[test]
fn a_tap_opens_the_word_it_lands_on() {
    let mut app = listed();
    touch_on(&mut app);
    let (x, y) = row_of(&app, "jīn tiān");

    click(&mut app, x, y);
    settle(&mut app);

    assert_eq!(said(&app), Some("今天 存自一段沒有保存的文字"));
}

/// Two quick clicks on two rows pick the second, and open nothing.
#[test]
fn clicks_on_two_rows_open_nothing() {
    let mut app = listed();
    let (first, second) = (row_of(&app, "nǐ hǎo"), row_of(&app, "jīn tiān"));

    click(&mut app, first.0, first.1);
    click(&mut app, second.0, second.1);
    settle(&mut app);

    assert!(is_open::<WordsRoot>(&mut app));
    assert!(
        said(&app).is_none_or(|said| !said.contains("沒有保存")),
        "{:?}",
        said(&app)
    );
}

/// Enter on a word of a page kept opens the copy through `url-open` and
/// lands on the word, as a page fetched again would once it opened.
#[test]
fn enter_opens_a_kept_page_at_the_word() {
    const PAGE: &str = "https://news.example/kept";
    let dir = temp_dir("words-open-kept");
    let kept = crate::client::kept::Kept::at(dir.join("articles"));
    kept.keep_text(PAGE, "颱風動態", TWO_SENTENCES);
    let mut session = fixture_session(None);
    session.kept = crate::ui::book::kept::Copies::new(Some(kept));
    let mut app = crate::ui::test_harness::headless_session_app(None, session);
    run_command(&mut app, &format!("url-open {PAGE}"));
    settle(&mut app);
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key(&mut app, character('s'));
    let other = text_file("words-open-not-the-page", "我們讀書。他說話。");
    choose_file(&mut app, &other);

    open_saved_word(&mut app);

    let open = app
        .world()
        .resource::<Bookmarks>()
        .origin()
        .map(Path::to_owned);
    assert_eq!(open, Some(PathBuf::from(PAGE)));
    assert_eq!(focus_start(&app), Some(saved_offset(&app)));
    clear_shelved(&other);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A place waits while a page is fetched and lands once its book opens;
/// with nothing being fetched, it is let go of.
#[test]
fn a_place_waits_only_while_a_page_is_fetched() {
    let page = text_file("words-open-page", TWO_SENTENCES);
    let mut app = headless_app();
    let offset = TWO_SENTENCES.find("你好").expect("in the text");
    let place = || WordPlace {
        origin: page.clone(),
        chapter: 0,
        offset,
    };

    app.insert_resource(place());
    settle(&mut app);
    assert!(
        !app.world().contains_resource::<WordPlace>(),
        "nothing was coming"
    );

    let _says = fetching(&mut app, "https://example.org/");
    app.insert_resource(place());
    settle(&mut app);
    assert!(app.world().contains_resource::<WordPlace>(), "it waits");

    choose_file(&mut app, &page);
    settle(&mut app);
    assert_eq!(focus_start(&app), Some(offset));
    assert!(!app.world().contains_resource::<WordPlace>());
    clear_shelved(&page);
}
