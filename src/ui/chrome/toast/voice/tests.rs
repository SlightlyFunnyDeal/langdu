//! What the voice's toasts say, and when they go.

use bevy_app::App;

use crate::ui::book::pieces::{PieceDouble, Said as Heard};
use crate::ui::chrome::toast::{Kind, Toasts};
use crate::ui::test_harness::{
    arriving, click_at, drawn_at, fetch_ended, headless_app, read_text, settle, speech_double,
    voiced, without_voice,
};
use plurimus::testing::{character, composed_frame, press_key};

/// An app whose missing voice is a download 42% of the way in.
fn fetching() -> (App, PieceDouble) {
    let mut app = headless_app();
    without_voice(&mut app);
    read_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character('f'));
    let double = arriving(&mut app, 42);
    (app, double)
}

/// What stands, newest first.
fn standing(app: &App) -> Vec<String> {
    let toasts = app.world().resource::<Toasts>();
    toasts.standing().map(str::to_owned).collect()
}

/// The voice loading is news as the session starts, and only news: it is
/// timed like any other, the head's badge standing for it after.
#[test]
fn the_voice_loading_is_said_as_news() {
    let app = headless_app();

    let journal = app.world().resource::<Toasts>().journal();
    let first = journal.first().expect("something was said");
    assert_eq!(first.text, "語音載入中…");
    assert_eq!(first.kind, Kind::Info);
    assert_eq!(standing(&app), Vec::<String>::new(), "it stayed");
}

/// A voice that is not there is a warning offering the key that brings
/// it, and a click on the offer starts the download, whose toast takes
/// the warning's place.
#[test]
fn a_missing_voice_is_offered_and_a_click_on_the_offer_fetches_it() {
    let mut app = headless_app();
    without_voice(&mut app);
    read_text(&mut app, "今天天氣很好。");
    settle(&mut app);
    assert_eq!(standing(&app), ["沒有聲音"]);
    let frame = composed_frame(&app);
    assert!(frame.contains("f 下 載  Qwen3"), "{frame}");

    let (x, y) = drawn_at(&app, "f 下");
    click_at(&mut app, x, y);
    arriving(&mut app, 42);

    assert_eq!(standing(&app), ["正在下載 Qwen3，42%"]);
}

/// The offer keeps its own words when another message comes or goes, which
/// rewords what stands.
#[test]
fn an_offer_keeps_its_words_as_other_messages_come_and_go() {
    let mut app = headless_app();
    without_voice(&mut app);
    read_text(&mut app, "今天天氣很好。");
    settle(&mut app);

    app.world_mut().resource_mut::<Toasts>().say("你好");
    settle(&mut app);
    settle(&mut app);

    assert_eq!(standing(&app), ["你好", "沒有聲音"]);
    let frame = composed_frame(&app);
    assert!(frame.contains("f 下 載  Qwen3"), "{frame}");
}

/// A download is one toast, its words following the progress, and one
/// line in the journal rather than one a step.
#[test]
fn a_download_is_one_toast_that_follows_it() {
    let (mut app, double) = fetching();

    double
        .says
        .send(Heard::Arriving(80))
        .expect("the app hears it");
    settle(&mut app);
    settle(&mut app);

    assert_eq!(standing(&app), ["正在下載 Qwen3，80%"]);
    assert!(
        composed_frame(&app).contains("80%"),
        "{}",
        composed_frame(&app)
    );
    let journal = app.world().resource::<Toasts>().journal();
    let downloads = journal
        .iter()
        .filter(|said| said.text.starts_with("正在下載"));
    assert_eq!(downloads.count(), 1, "{journal:?}");
}

/// A download that ends takes its toast with it; one that failed leaves
/// the voice missing, and offered again.
#[test]
fn a_download_that_ends_goes_and_a_failed_one_is_offered_again() {
    let (mut app, double) = fetching();

    fetch_ended(&mut app, &double, Err("the network went away".to_owned()));

    let standing = standing(&app);
    let arriving = standing.iter().any(|said| said.starts_with("正在下載"));
    assert!(!arriving, "{standing:?}");
    assert!(standing.contains(&"沒有聲音".to_owned()), "{standing:?}");
}

/// A download's toast clicked away stays away while the download goes on.
#[test]
fn a_download_put_away_is_not_said_again_as_it_moves() {
    let (mut app, double) = fetching();
    settle(&mut app);
    let (x, y) = drawn_at(&app, "正在");
    click_at(&mut app, x, y);
    settle(&mut app);
    assert_eq!(standing(&app), Vec::<String>::new(), "the click missed");

    double
        .says
        .send(Heard::Arriving(80))
        .expect("the app hears it");
    settle(&mut app);

    assert_eq!(standing(&app), Vec::<String>::new());
}

/// A reader who wants no voice is left the corner the warning covers.
#[test]
fn a_missing_voice_is_told_no_longer_than_any_warning() {
    let mut app = headless_app();
    without_voice(&mut app);
    assert_eq!(standing(&app), ["沒有聲音"]);

    app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
    settle(&mut app);

    assert_eq!(standing(&app), Vec::<String>::new());
}

/// A voice broken for any other reason is an error that stays, and goes
/// once the voice is back.
#[test]
fn a_broken_voice_is_an_error_until_it_is_back() {
    let mut app = headless_app();
    speech_double(&app).failed("no device");
    settle(&mut app);
    app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
    assert_eq!(standing(&app), ["語音：no device"]);
    let journal = app.world().resource::<Toasts>().journal();
    assert_eq!(journal.last().map(|said| said.kind), Some(Kind::Error));

    let app = voiced(app);

    assert_eq!(standing(&app), Vec::<String>::new());
}
