//! The reader built again as its dictionaries change, with no restart.

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::Rebuilding;
use crate::client::fixtures::{FIXTURE_ADDED, fixture_added, fixture_shelved_reader, temp_dir};
use crate::client::shelf::Shelved;
use crate::dictionary::CEDICT;
use crate::reader::Reader;
use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::navigate::Focus;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    answer_speech, fixture_session, focused_span, headless_app_over, page_index, read_text,
    run_command, said, settle, speech_double, voiced,
};
use crate::ui::voice::playback::Player;
use crate::ui::voice::transport::Transport;
use crate::ui::voice::voicing::Voicing;
use plurimus::testing::{character, press_key};

/// Where the voice stands.
fn transport(app: &App) -> &Transport {
    app.world().resource::<Transport>()
}

/// The added dictionary's row, its file in the session's directory.
fn added(is_enabled: bool) -> Shelved {
    Shelved {
        name: FIXTURE_ADDED.to_owned(),
        file: Some("added.ldict".to_owned()),
        is_enabled,
        fetched: None,
    }
}

/// An app reading 今天天氣好 over both fixture dictionaries, the added one
/// kept compiled in a directory of the test's own, with the focus on 天氣.
fn reading(name: &str) -> App {
    let dir = temp_dir(name);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("added.ldict"), fixture_added().compiled()).expect("written");
    let mut settings = fixture_session(None).preferences.settings().clone();
    settings.dictionaries = vec![Shelved::cedict(true), added(true)];
    let mut session = fixture_session(None);
    let locale = crate::common::i18n::Locale::ZhHant;
    session.preferences = Preferences::new(settings, None, dir, locale, None);
    let mut app = headless_app_over(fixture_shelved_reader(), None, session);
    read_text(&mut app, "今天天氣好");
    run_command(&mut app, "focus-move right");
    settle(&mut app);
    assert_eq!(focused(&app), "天氣");
    app
}

/// The word the focus rests on.
fn focused(app: &App) -> String {
    let reading = app.world().resource::<Reading>();
    let focus = app.world().resource::<Focus>();
    let word = focus.word(reading).expect("a focus");
    reading.document().text()[word].to_owned()
}

/// Lists `rows`, as the Dictionaries tab does.
fn reshelve(app: &mut App, rows: Vec<Shelved>) {
    let mut preferences = app.world_mut().resource_mut::<Preferences>();
    preferences.reshelve(rows).expect("kept");
}

/// Runs frames until no rebuild is under way, or a few seconds have gone.
fn rebuilt(app: &mut App) {
    settle(app);
    for _ in 0..500 {
        if app.world().resource::<Rebuilding>().running.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        settle(app);
    }
    assert!(app.world().resource::<Rebuilding>().running.is_none());
    settle(app);
}

/// The dictionaries the card offers for 好.
fn offered_for_good(app: &App) -> Vec<String> {
    let reader = app.world().resource::<Reading>().reader();
    reader
        .look_up("好", &[])
        .into_iter()
        .map(|found| found.dictionary.to_owned())
        .collect()
}

/// Disabling a dictionary takes it off the card once the reader is built
/// again, with no restart, the focus staying on its word and the change
/// said. Enabling it brings it back.
#[test]
fn a_dictionary_disabled_or_enabled_is_in_use_at_once() {
    let mut app = reading("reread-toggle");
    assert_eq!(offered_for_good(&app), [CEDICT, FIXTURE_ADDED]);

    reshelve(&mut app, vec![Shelved::cedict(true), added(false)]);
    rebuilt(&mut app);
    assert_eq!(offered_for_good(&app), [CEDICT]);
    assert_eq!(focused(&app), "天氣");
    assert_eq!(said(&app), Some(&*rust_i18n::t!("dictionaries.in-use")));
    let in_use: *const Reader = app.world().resource::<Reading>().reader();
    let voicing: *const Reader = app.world().resource::<Voicing>().reader();
    assert!(
        std::ptr::eq(in_use, voicing),
        "a voice switched to reads another"
    );

    reshelve(&mut app, vec![Shelved::cedict(true), added(true)]);
    rebuilt(&mut app);
    assert_eq!(offered_for_good(&app), [CEDICT, FIXTURE_ADDED]);
}

/// A move only reorders the card: the reader in use stays.
#[test]
fn a_move_builds_nothing() {
    let mut app = reading("reread-move");
    let before: *const Reader = app.world().resource::<Reading>().reader();
    reshelve(&mut app, vec![added(true), Shelved::cedict(true)]);
    settle(&mut app);
    assert!(app.world().resource::<Rebuilding>().running.is_none());
    let after: *const Reader = app.world().resource::<Reading>().reader();
    assert!(std::ptr::eq(before, after));
}

/// A change while a reader is being built waits for it, and then one more
/// is built from the list as it stands: the first is never put in use.
#[test]
fn a_change_while_building_builds_once_more() {
    let mut app = reading("reread-twice");
    reshelve(&mut app, vec![Shelved::cedict(true), added(false)]);
    settle(&mut app);
    assert!(app.world().resource::<Rebuilding>().running.is_some());
    reshelve(&mut app, vec![Shelved::cedict(false), added(false)]);
    rebuilt(&mut app);
    rebuilt(&mut app);

    let in_use = rust_i18n::t!("dictionaries.in-use");
    let journal = app.world().resource::<Toasts>().journal();
    let swaps = journal.iter().filter(|said| said.text == in_use).count();
    assert_eq!(swaps, 1, "{journal:?}");
    assert_eq!(offered_for_good(&app), Vec::<String>::new());
}

/// A voice reading a long text, the reader a page ahead of it, reads on
/// through the text read again: the sentence, the page and the focus kept,
/// and the next sentence asked through the new reader.
#[test]
fn a_voice_reads_on_through_a_rebuild_and_the_page_stays() {
    let mut app = voiced(reading("reread-voice"));
    // Distinct sentences, so that none is a clip already kept.
    let long: String = (0..180)
        .flat_map(|day| ["第", &day.to_string(), "天天氣很好。"].map(str::to_owned))
        .collect();
    read_text(&mut app, &long);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    let (page, sentence) = (page_index(&app), transport(&app).reading_from());
    let at = focused_span(&app).expect("a focus").start;
    assert_eq!(page, 1);
    answer_speech(&mut app);

    reshelve(&mut app, vec![Shelved::cedict(true), added(false)]);
    rebuilt(&mut app);

    assert!(
        transport(&app).is_reading(),
        "the rebuild stopped the voice"
    );
    assert_eq!(transport(&app).reading_from(), sentence);
    assert_eq!(page_index(&app), page, "the rebuild took the page");
    assert_eq!(focused_span(&app).map(|word| word.start), Some(at));
    // What was asked before the swap is answered, until the voice asks
    // again.
    let handed = (0..4).find_map(|_| {
        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);
        let asked = speech_double(&app).request()?;
        for sentence in asked.batch.sentences() {
            speech_double(&app).spoke(sentence, 1.0);
        }
        asked.reader
    });
    let handed = handed.expect("the next sentence asked through the new reader");
    let in_use = app.world().resource::<Reading>().reader();
    assert!(std::ptr::eq(std::sync::Arc::as_ptr(&handed), in_use));
}
