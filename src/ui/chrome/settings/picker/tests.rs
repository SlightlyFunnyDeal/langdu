//! The voice picker, opened from the settings' voice row.

use crate::client::fetch::Fetchable;
use crate::client::voice::VoiceKind;
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{Picker, VoiceRow, VoicesRoot};
use crate::ui::book::pieces::Said;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::settings::tests::go_to;
use crate::ui::chrome::settings::{Field, SettingsRoot};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    LAST_CELL, arriving, fetch_ended, fetching, headless_app, holder, is_asking, is_open,
    press_burst, read_text, run_command, settle, speech_double, voiced, with_qwen3_fetched,
};
use crate::ui::voice::transport::Transport;
use crate::ui::voice::voicing::Voicing;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with};

fn press_all(app: &mut App, keys: impl IntoIterator<Item = Key>) {
    for key in keys {
        press_key(app, key);
        settle(app);
    }
}

/// The settings open on the voice's row, and `key` pressed on it.
fn open_with(app: &mut App, key: Key) {
    run_command(app, "settings-open");
    settle(app);
    go_to(app, Field::Voice);
    press_all(app, [key]);
}

fn rows(app: &App) -> &[VoiceRow] {
    app.world().resource::<Picker>().rows()
}

/// The speakers listed, by name.
fn listed(app: &App) -> Vec<&'static str> {
    rows(app)
        .iter()
        .filter_map(|row| match row {
            VoiceRow::Speaker { speaker, .. } => Some(speaker.name),
            VoiceRow::Model { .. } => None,
        })
        .collect()
}

#[test]
fn the_voice_row_opens_the_picker_and_esc_goes_back_to_the_form() {
    let mut app = headless_app();
    open_with(&mut app, character(' '));
    assert!(is_open::<VoicesRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Voices);
    let frame = composed_frame(&app);
    assert!(frame.contains("vivian"), "{frame}");
    assert!(frame.contains("需 下 載  2.5 GB"), "{frame}");
    assert!(frame.contains("✓"), "the speaker reading is not marked");

    press_all(&mut app, [Key::Escape]);
    assert!(!is_open::<VoicesRoot>(&mut app));
    assert!(is_open::<SettingsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Settings);

    press_all(&mut app, [Key::Enter]);
    assert!(is_open::<VoicesRoot>(&mut app), "Enter did not open it");
}

/// What is typed narrows the speakers, and a voice's heading goes with
/// the last of them; a voice's own name keeps every speaker of it.
#[test]
fn a_heading_stays_only_while_a_speaker_under_it_matches() {
    let mut app = headless_app();
    open_with(&mut app, character(' '));
    press_all(&mut app, "eric".chars().map(character));

    assert_eq!(listed(&app), ["eric"]);
    assert!(matches!(
        rows(&app),
        [
            VoiceRow::Model {
                voice: VoiceKind::Qwen3,
                ..
            },
            _
        ]
    ));

    press_all(&mut app, std::iter::repeat_n(Key::Backspace, 4));
    press_all(&mut app, "primetts".chars().map(character));
    assert_eq!(listed(&app), ["xinran", "anchen", "bowen"]);
}

/// A speaker whose voice is not there asks for it, and reads once it has
/// arrived, while the picker says how far it has got.
#[test]
fn a_speaker_of_a_voice_not_there_is_read_with_once_it_is() {
    let mut app = voiced(headless_app());
    app.world_mut().resource_mut::<Voicing>().on_the_cpu();
    open_with(&mut app, character(' '));
    press_all(&mut app, "bowen".chars().map(character));
    press_all(&mut app, [Key::Enter]);

    assert!(!is_open::<VoicesRoot>(&mut app));
    let double = arriving(&mut app, 42);
    assert_eq!(double.what, Fetchable::PrimeTts);
    let speaker = |app: &App| app.world().resource::<Voicing>().speaker().to_owned();
    assert_eq!(speaker(&app), VoiceKind::Qwen3.default_speaker());

    press_all(&mut app, [Key::Enter]);
    press_all(&mut app, "primetts".chars().map(character));
    let frame = composed_frame(&app);
    assert!(frame.contains("42%"), "{frame}");
    double.says.send(Said::Arriving(57)).expect("heard");
    for _ in 0..4 {
        settle(&mut app);
    }
    let frame = composed_frame(&app);
    assert!(frame.contains("57%"), "{frame}");

    fetch_ended(&mut app, &double, Ok(None));
    assert_eq!(speaker(&app), "bowen");
}

/// A voice looked for in a folder no fetch lands in is listed, and none of
/// its speakers can be picked.
#[test]
fn a_speaker_of_a_voice_no_fetch_would_bring_is_not_picked() {
    let mut app = voiced(headless_app());
    app.world_mut()
        .resource_mut::<Voicing>()
        .fetched_at("/nowhere/qwen3".into());
    open_with(&mut app, character(' '));
    press_all(&mut app, "serena".chars().map(character));
    press_all(&mut app, [Key::Enter]);

    assert!(is_open::<VoicesRoot>(&mut app), "it closed on nothing");
    assert!(!is_asking(&app));
    let speaker = app.world().resource::<Voicing>().speaker().to_owned();
    assert_eq!(speaker, VoiceKind::Qwen3.default_speaker());
}

/// Enter on a speaker reads with them, keeps them in the settings, and
/// leaves the form standing under the picker it closes.
#[test]
fn a_pick_reads_with_them_and_keeps_them() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-pick");
    open_with(&mut app, character(' '));
    press_all(&mut app, [Key::ArrowDown, Key::Enter]);

    assert!(!is_open::<VoicesRoot>(&mut app));
    assert!(is_open::<SettingsRoot>(&mut app));
    assert_eq!(app.world().resource::<Voicing>().speaker(), "serena");
    let kept = app.world().resource::<Preferences>().settings();
    assert_eq!(kept.speaker.as_deref(), Some("serena"));
    assert_eq!(kept.voice, VoiceKind::Qwen3);
    let _ = std::fs::remove_dir_all(dir);
}

/// A name and its Enter arriving between two ticks read with the speaker
/// named, not the one in hand before any of it was typed.
#[test]
fn a_name_sent_with_its_enter_reads_with_who_it_names() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-burst");
    open_with(&mut app, character(' '));

    press_burst(
        &mut app,
        "serena".chars().map(character).chain([Key::Enter]),
    );
    settle(&mut app);

    assert!(!is_open::<VoicesRoot>(&mut app));
    assert_eq!(app.world().resource::<Voicing>().speaker(), "serena");
    let _ = std::fs::remove_dir_all(dir);
}

/// The picker puts down the pass in flight and holds the reading and the
/// queue while it stands; closing it reads on from where it held and asks
/// again.
#[test]
fn the_picker_holds_the_reading_and_the_queue_until_it_closes() {
    let mut app = voiced(headless_app());
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character(' '));
    assert!(speech_double(&app).asked().is_some(), "nothing was asked");

    open_with(&mut app, character(' '));
    let transport = app.world().resource::<Transport>();
    assert!(transport.is_paused(), "the reading sounded on");
    assert_eq!(transport.reading_from(), Some(0));
    speech_double(&app).cancelled();
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(speech_double(&app).asked(), None, "the queue asked");

    press_all(&mut app, [Key::Escape, Key::Escape]);
    let transport = app.world().resource::<Transport>();
    assert!(!transport.is_paused(), "the reading stayed held");
    assert_eq!(transport.reading_from(), Some(0));
    assert!(
        speech_double(&app).asked().is_some(),
        "it was not asked again"
    );
}

/// A click outside a question asked over the picker closes neither, and the
/// picker goes on narrowing and holding the reading.
#[test]
fn a_refused_close_leaves_the_picker_as_it_was() {
    let mut app = voiced(headless_app());
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character(' '));
    open_with(&mut app, character(' '));
    let _fetch = fetching(&mut app, "https://example.com/");
    press_key_with(
        &mut app,
        character('c'),
        KeyModifiers::none().with_ctrl(true),
    );
    settle(&mut app);
    assert!(is_asking(&app), "quitting did not ask");

    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);
    assert!(is_asking(&app));
    press_all(&mut app, [Key::Escape]);
    assert!(!is_asking(&app));
    assert!(is_open::<VoicesRoot>(&mut app));

    let transport = app.world().resource::<Transport>();
    assert!(transport.is_paused(), "the reading sounded on");
    press_all(&mut app, "eric".chars().map(character));
    assert_eq!(listed(&app), ["eric"]);
}

/// End and Home land on the last and first speaker that can be picked,
/// and Page Down moves the pick on.
#[test]
fn the_edges_and_a_page_move_the_pick() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-edges");
    open_with(&mut app, character(' '));

    press_all(&mut app, [Key::End]);
    assert_eq!(in_hand(&mut app), Some("bowen"));
    press_all(&mut app, [Key::Home]);
    assert_eq!(in_hand(&mut app), Some("vivian"));
    press_all(&mut app, [Key::PageDown]);
    assert_ne!(in_hand(&mut app), Some("vivian"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The speaker the pick is on.
fn in_hand(app: &mut App) -> Option<&'static str> {
    let world = app.world_mut();
    let at = world
        .query_filtered::<&crate::ui::chrome::overlay::Pick, bevy_ecs::prelude::With<super::VoicesRows>>()
        .single(world)
        .expect("the list")
        .at();
    match app.world().resource::<Picker>().rows().get(at) {
        Some(VoiceRow::Speaker { speaker, .. }) => Some(speaker.name),
        _ => None,
    }
}

/// Rests the pick where it is, as long as a sample waits for.
fn rest(app: &mut App) {
    app.world_mut().resource_mut::<super::Sampling>().rest();
    app.update();
}

fn is_sample_in_sink(app: &App) -> bool {
    app.world().resource::<super::Sampling>().is_in_sink()
}

fn is_waiting(app: &App) -> bool {
    app.world().resource::<super::Sampling>().is_waiting()
}

/// A speaker of the voice reading, rested on, is asked of its thread and
/// played; their sample is kept, so coming back plays it unasked.
#[test]
fn a_rested_speaker_is_heard_and_their_sample_kept() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-sample");
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character(' '));
    let _ = speech_double(&app).asked();
    open_with(&mut app, character(' '));
    speech_double(&app).cancelled();
    press_all(&mut app, [Key::ArrowDown]);
    app.update();

    rest(&mut app);
    let asked = speech_double(&app).request().expect("the sample was asked");
    assert_eq!(asked.speaker, "serena");
    assert_eq!(asked.batch.sentences(), [crate::client::voice::SAMPLE]);
    speech_double(&app).spoke(crate::client::voice::SAMPLE, 0.5);
    app.update();
    app.update();
    assert!(is_sample_in_sink(&app), "the sample did not play");

    app.world_mut().resource_mut::<super::Sampling>().put_down();
    press_all(&mut app, [Key::ArrowUp, Key::ArrowDown]);
    app.update();
    rest(&mut app);
    app.update();
    assert!(is_sample_in_sink(&app), "the kept sample did not play");
    assert!(!is_waiting(&app), "the sample played is waited for");
    assert!(
        speech_double(&app).request().is_none(),
        "it was asked again"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A sample asked for while a pass is in flight is refused, and asked for
/// again once the pass ends; the wait for that is the thread's to end.
#[test]
fn a_sample_refused_by_a_busy_voice_is_asked_for_once_it_is_free() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-refused");
    read_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character(' '));
    let _ = speech_double(&app).asked();
    open_with(&mut app, character(' '));
    assert!(is_waiting(&app), "the pick has yet to rest");

    rest(&mut app);
    assert!(speech_double(&app).request().is_none(), "it was asked for");
    assert!(!is_waiting(&app));

    // The reply may be taken after the samples have been looked at, which
    // leaves the asking to the frame after.
    speech_double(&app).cancelled();
    app.update();
    app.update();
    let asked = speech_double(&app).request().expect("asked for again");
    assert_eq!(asked.batch.sentences(), [crate::client::voice::SAMPLE]);
    let _ = std::fs::remove_dir_all(dir);
}

/// A speaker whose voice is not there can be picked, but has no sample to
/// play until it is, unless one is built in: that is heard whichever voice
/// reads, with no thread asked.
#[test]
fn a_speaker_whose_voice_is_not_there_is_sampled_only_where_built_in() {
    for (reading, speaker, is_heard) in [
        (VoiceKind::Qwen3, "bowen", false),
        (VoiceKind::Qwen3, "serena", true),
        (VoiceKind::Kokoro, "eric", true),
    ] {
        let mut app = voiced(headless_app());
        app.world_mut()
            .resource_mut::<Voicing>()
            .reading_as(reading);
        open_with(&mut app, character(' '));
        press_all(&mut app, speaker.chars().map(character));
        assert_eq!(in_hand(&mut app), Some(speaker));

        rest(&mut app);

        assert_eq!(is_sample_in_sink(&app), is_heard, "{speaker}");
        assert!(speech_double(&app).request().is_none(), "{speaker}");
    }
}

/// Opens the picker on the voice reading, rests on its second speaker,
/// plays their sample, and closes the picker and the form.
fn sample_then_close(app: &mut App) {
    open_with(app, character(' '));
    speech_double(app).cancelled();
    press_all(app, [Key::ArrowDown]);
    rest(app);
    let _ = speech_double(app).request().expect("the sample was asked");
    speech_double(app).spoke(crate::client::voice::SAMPLE, 0.5);
    app.update();
    app.update();
    assert!(is_sample_in_sink(app), "the sample did not play");
    press_all(app, [Key::Escape, Key::Escape]);
    assert!(!is_open::<SettingsRoot>(app));
}

/// A reading held before the picker opened stays held through a sample
/// and the close, where it was.
#[test]
fn a_reading_held_before_a_sample_stays_held_after_it() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-held");
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character(' '));
    let _ = speech_double(&app).asked();
    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(app.world().resource::<Transport>().is_paused());

    sample_then_close(&mut app);
    let transport = app.world().resource::<Transport>();
    assert!(transport.is_paused(), "the close set the reading sounding");
    assert_eq!(transport.reading_from(), Some(0));
    assert!(!is_sample_in_sink(&app));
    let _ = std::fs::remove_dir_all(dir);
}

/// With nothing being read, a sample and the close start no reading.
#[test]
fn a_sample_with_nothing_read_starts_nothing() {
    let mut app = voiced(headless_app());
    let dir = with_qwen3_fetched(&mut app, "picker-unread");
    read_text(&mut app, "今天天氣很好。");
    settle(&mut app);

    sample_then_close(&mut app);
    assert_eq!(app.world().resource::<Transport>().reading_from(), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// A filter matching no voice says so as the help and the file picker do:
/// in the same words, in the same style.
#[test]
fn a_filter_matching_no_voice_says_so() {
    let mut app = headless_app();
    open_with(&mut app, character(' '));
    press_all(&mut app, "zzzz".chars().map(character));

    let frame = plurimus::testing::composed_frame(&app);
    assert!(frame.contains("沒 有 相 符 的 聲 音"), "{frame}");
    let doc = app
        .world()
        .resource::<crate::ui::chrome::theme::Theme>()
        .doc;
    assert!(
        crate::ui::test_harness::is_drawn_in(&app, "符", doc),
        "drawn as the others are"
    );
}
