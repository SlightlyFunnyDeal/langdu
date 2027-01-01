//! How soon the window comes back for another frame.

use bevy_winit::{UpdateMode, WinitSettings};

use super::saying::redraws_during;
use super::{windowed, windowed_reading};
use crate::client::wake::{channel, wake_with};
use crate::common::text::as_book;
use crate::reader::Chapter;
use crate::test_process::in_own_process;
use crate::ui::chrome::settings::{OpenVoices, Sampling, VoicesRoot};
use crate::ui::desktop::{BUSY_WAIT, IDLE_WAIT, pace_frames};
use crate::ui::queue::tasks::{TaskKind, Tasks};
use crate::ui::reading::pictures::tests::{book_showing, chapter_with, halved, hearing};
use crate::ui::test_harness::{
    chapter, fixture_session, is_open, press_burst, run_command, settle, speech_double, voiced,
    with_qwen3_fetched,
};
use crate::ui::voice::playback::Player;
use plurimus::testing::character;

/// The pace the frame ends on.
fn paced(app: &mut bevy_app::App) -> UpdateMode {
    app.init_resource::<WinitSettings>();
    (app.world_mut().run_system_cached(pace_frames)).expect("the system runs");
    app.world().resource::<WinitSettings>().focused_mode
}

fn idle() -> UpdateMode {
    UpdateMode::reactive_low_power(IDLE_WAIT)
}

fn busy() -> UpdateMode {
    UpdateMode::reactive_low_power(BUSY_WAIT)
}

/// A task and a chapter's pictures are heard from through a thread that
/// wakes the window, so neither brings its frames back sooner.
#[test]
fn work_on_a_thread_leaves_the_window_idle() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);
    app.world_mut()
        .resource_mut::<Tasks>()
        .start(TaskKind::Refresh { feeds: 1 });
    let _says = hearing(&mut app);

    assert_eq!(paced(&mut app), idle());
}

/// The follow-along reads how far a clip has got each frame, and no thread
/// says so. Before there is one, the voice's thread wakes the window with it.
#[test]
fn a_reading_brings_the_frames_back_quickly_only_while_it_sounds() {
    let mut app = voiced(windowed_reading(
        Some(as_book(
            "天氣".to_owned(),
            "今天天氣很好。你好世界。".to_owned(),
        )),
        fixture_session(None),
    ));
    settle(&mut app);
    let speak = |app: &mut bevy_app::App, sentence| {
        speech_double(app).spoke(sentence, 1.0);
        settle(app);
    };

    run_command(&mut app, "playback-toggle");
    assert_eq!(paced(&mut app), idle(), "the first sentence is not spoken");
    speak(&mut app, "今天天氣很好。");
    assert_eq!(paced(&mut app), busy(), "it sounds");

    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!(paced(&mut app), idle(), "the next is not spoken");
    speak(&mut app, "你好世界。");
    assert_eq!(paced(&mut app), busy(), "it sounds");

    run_command(&mut app, "playback-toggle");
    assert_eq!(paced(&mut app), idle(), "it is held");
}

/// A picture is turned from by how far the sink is, which holds no
/// sentence in a chapter that is only one.
#[test]
fn a_picture_rested_on_brings_the_frames_back_quickly() {
    let mut book = book_showing(halved(400, 400));
    let text = Chapter::from_text("你好世界。".to_owned());
    book.chapters = vec![text, chapter_with("", "plate.png")];
    let mut app = voiced(windowed_reading(Some(book), fixture_session(None)));
    settle(&mut app);
    run_command(&mut app, "playback-toggle");
    speech_double(&app).spoke("你好世界。", 1.0);
    settle(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);

    assert_eq!(chapter(&app), 1);
    assert_eq!(paced(&mut app), busy());
}

/// The voice picker brings the frames back quickly only while a speaker
/// whose sample may play is rested on, not for as long as it stands.
#[test]
fn the_voice_picker_paces_by_the_sample_waiting() {
    let pick = |app: &mut bevy_app::App| {
        app.world_mut().write_message(OpenVoices);
        settle(app);
        settle(app);
        assert!(is_open::<VoicesRoot>(app));
    };
    let mut app = voiced(windowed(fixture_session(None)));
    pick(&mut app);
    press_burst(&mut app, "bowen".chars().map(character));
    settle(&mut app);
    assert_eq!(paced(&mut app), idle(), "no voice there, no sample");

    let mut app = voiced(windowed(fixture_session(None)));
    let models = with_qwen3_fetched(&mut app, "pacing-picker");
    pick(&mut app);
    assert_eq!(paced(&mut app), busy(), "the sample would play late");

    app.world_mut().resource_mut::<Sampling>().rest();
    settle(&mut app);
    let asked = speech_double(&app).asked();
    assert!(asked.is_some(), "it was not asked for");
    assert_eq!(paced(&mut app), idle(), "the sample's reply wakes it");
    let _ = std::fs::remove_dir_all(models);
}

/// What a thread sent may be drawn a frame after the one that takes it, so
/// that one asks for another and no more. Frames that each hear a send are
/// paced instead, so a thread sending without a pause does not draw without
/// one.
#[test]
fn a_send_draws_one_frame_more_and_a_flood_is_paced() {
    in_own_process(
        "ui::desktop::tests::pacing::a_send_draws_one_frame_more_and_a_flood_is_paced",
        || {
            let mut app = windowed(fixture_session(None));
            settle(&mut app);
            wake_with(|| ());
            let (says, _heard) = channel();
            let ended = |app: &mut bevy_app::App| {
                let mut pace = idle();
                let redraws = redraws_during(app, |app| pace = paced(app));
                (pace, redraws)
            };
            assert_eq!(ended(&mut app), (idle(), 0));

            says.send(()).expect("heard");
            assert_eq!(ended(&mut app), (idle(), 1));
            assert_eq!(ended(&mut app), (idle(), 0));

            says.send(()).expect("heard");
            assert_eq!(ended(&mut app), (idle(), 1));
            says.send(()).expect("heard");
            assert_eq!(ended(&mut app), (busy(), 0));
            assert_eq!(ended(&mut app), (idle(), 0));
        },
    );
}
