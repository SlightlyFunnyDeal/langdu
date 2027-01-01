//! A piece asked for, fetched by a doubled thread and put to use.

use std::sync::atomic::Ordering;

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{PieceDouble, Pieces, Said, Underway, WantPiece, called};
use crate::client::fetch::Fetchable;
use crate::client::paths::data_dir;
use crate::client::shelf::Shelved;
use crate::client::voice::VoiceKind;
use crate::test_process::in_own_process;
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::queue::tasks::{Task, TaskId, Tasks};
use crate::ui::reading::welcome::Equipment;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    agree, fetch_ended, fetch_started, headless_app, is_asking, read_text, run_command, said,
    settle, staged_dictionary, task_rows, temp_dir, voiced, without_translator, without_voice,
};
use crate::ui::voice::speech::Speech;
use crate::ui::voice::voicing::{SwitchVoice, Voicing};
use plurimus::testing::{character, composed_frame, press_key};

/// An app whose voice is not there, so that its thread ended as it started.
/// On the CPU, so that a voice started here opens no graphics device.
fn voiceless() -> App {
    let mut app = headless_app();
    without_voice(&mut app);
    app.world_mut().resource_mut::<Voicing>().on_the_cpu();
    app
}

/// Asks for `what`, agreeing to its size, and answers with the fetch that
/// starts, if one does.
fn agreed(app: &mut App, what: Fetchable) -> Option<PieceDouble> {
    run_command(app, &format!("fetch {}", what.name()));
    agree(app);
    fetch_started(app)
}

fn underway(app: &App, what: Fetchable) -> Option<Underway> {
    app.world().resource::<Pieces>().underway(what)
}

fn cancel(app: &mut App, at: usize) {
    let mut tasks = app.world_mut().resource_mut::<Tasks>();
    let ids: Vec<TaskId> = tasks.rows().map(Task::id).collect();
    tasks.cancel(ids[at]);
    settle(app);
}

/// The speaker reading, and their voice.
fn reading_as(app: &App) -> (VoiceKind, String) {
    let voicing = app.world().resource::<Voicing>();
    (voicing.voice(), voicing.speaker().to_owned())
}

/// The key asks for the voice in use, says its size, and downloads nothing
/// until that is agreed to.
#[test]
fn the_key_asks_before_the_voice_in_use_is_downloaded() {
    let mut app = voiceless();

    press_key(&mut app, character('f'));
    settle(&mut app);
    settle(&mut app);

    assert!(is_asking(&app));
    let frame = composed_frame(&app);
    assert!(frame.contains("Qwen3"), "{frame}");
    assert!(frame.contains("2.5 GB"), "{frame}");
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(fetch_started(&app).is_none(), "it was refused");
    assert_eq!(task_rows(&app), [] as [[String; 4]; 0]);

    let double = agreed(&mut app, Fetchable::Qwen3).expect("it was agreed to");
    assert_eq!(double.what, Fetchable::Qwen3);
    assert_eq!(task_rows(&app).len(), 1);
}

/// How far it has got is the task's note, and what it is asked for again is
/// refused while it arrives.
#[test]
fn a_piece_arriving_is_followed_and_not_fetched_twice() {
    let mut app = voiceless();
    let double = agreed(&mut app, Fetchable::Kokoro).expect("started");

    for percent in [3, 41, 42] {
        double.says.send(Said::Arriving(percent)).expect("heard");
    }
    settle(&mut app);

    assert_eq!(task_rows(&app)[0][0], "Kokoro");
    assert_eq!(task_rows(&app)[0][3], "42%");
    let arriving = Some(Underway::Arriving(42));
    assert_eq!(underway(&app, Fetchable::Kokoro), arriving);
    assert!(agreed(&mut app, Fetchable::Kokoro).is_none());
    assert_eq!(task_rows(&app).len(), 1);
    assert_eq!(said(&app), Some("Kokoro 已在下載"));
}

/// One is fetched at a time, and the next is not started while the thread
/// of a cancelled one may still be writing.
#[test]
fn a_second_piece_waits_until_the_first_ones_thread_has_ended() {
    let mut app = voiceless();
    let first = agreed(&mut app, Fetchable::Kokoro).expect("started");
    assert!(agreed(&mut app, Fetchable::PrimeTts).is_none());
    assert_eq!(task_rows(&app)[1][3], "等候中");
    let waiting = Some(Underway::Waiting);
    assert_eq!(underway(&app, Fetchable::PrimeTts), waiting);

    cancel(&mut app, 0);

    assert!(first.stop.load(Ordering::Relaxed), "its thread is told");
    assert_eq!(underway(&app, Fetchable::Kokoro), None);
    assert!(fetch_started(&app).is_none(), "the first is still writing");
    fetch_ended(&mut app, &first, Err("the download was stopped".to_owned()));
    let second = fetch_started(&app).expect("its turn");
    assert_eq!(second.what, Fetchable::PrimeTts);
    assert!(
        !said(&app).is_some_and(|told| told.contains("stopped")),
        "a cancelled one says nothing"
    );
}

/// One cancelled before its turn is never fetched.
#[test]
fn a_piece_cancelled_while_it_waits_is_not_fetched() {
    let mut app = voiceless();
    let first = agreed(&mut app, Fetchable::Kokoro).expect("started");
    agreed(&mut app, Fetchable::PrimeTts);

    cancel(&mut app, 1);
    fetch_ended(&mut app, &first, Ok(None));

    assert!(fetch_started(&app).is_none());
}

/// Why one failed is said, and the next still gets its turn.
#[test]
fn a_piece_that_failed_says_why() {
    let mut app = voiceless();
    let first = agreed(&mut app, Fetchable::Kokoro).expect("started");
    agreed(&mut app, Fetchable::PrimeTts);

    fetch_ended(&mut app, &first, Err("no route to host".to_owned()));

    assert_eq!(task_rows(&app)[0][2], "失敗");
    let told = said(&app).expect("it was said");
    assert!(told.contains("no route to host"), "{told}");
    assert!(fetch_started(&app).is_some());
}

/// The voice in use starts once it is there, its speaker as they were and
/// the settings too; one fetched for another day changes nothing.
#[test]
fn the_voice_in_use_starts_once_it_has_arrived() {
    let mut app = voiceless();
    let other = agreed(&mut app, Fetchable::PrimeTts).expect("started");
    fetch_ended(&mut app, &other, Ok(None));
    let before = reading_as(&app);
    assert_eq!(before.0, VoiceKind::Qwen3);
    let is_first = |app: &App| {
        let state = format!("{:?}", app.world().resource::<Speech>().state());
        state.contains("no such directory")
    };
    assert!(is_first(&app), "another voice started this one");

    let double = agreed(&mut app, Fetchable::Qwen3).expect("started");
    fetch_ended(&mut app, &double, Ok(None));

    assert!(!is_first(&app), "no thread was started for it");
    assert_eq!(reading_as(&app), before);
    let kept = &app.world().resource::<Preferences>().settings().speaker;
    assert_eq!(*kept, None, "nobody picked them");
}

/// Who was picked while their voice was not there reads once it is, the
/// last one picked of it.
#[test]
fn a_speaker_picked_before_their_voice_was_there_reads_with_it() {
    let mut app = voiceless();
    let pick = |app: &mut App, speaker: &str| {
        app.world_mut().write_message(WantPiece {
            what: Fetchable::PrimeTts,
            wish: Some(SwitchVoice {
                voice: VoiceKind::PrimeTts,
                speaker: speaker.to_owned(),
            }),
        });
        settle(app);
    };
    pick(&mut app, "xinran");
    agree(&mut app);
    let double = fetch_started(&app).expect("agreed to");
    pick(&mut app, "anchen");
    assert_eq!(reading_as(&app).0, VoiceKind::Qwen3);

    fetch_ended(&mut app, &double, Ok(None));

    let picked = (VoiceKind::PrimeTts, "anchen".to_owned());
    assert_eq!(reading_as(&app), picked);
}

/// Who was picked waits for their own voice: another piece arriving first
/// leaves them waiting, and reads as nobody new.
#[test]
fn a_speaker_picked_waits_for_their_own_voice() {
    let mut app = voiceless();
    let kokoro = agreed(&mut app, Fetchable::Kokoro).expect("agreed to");
    app.world_mut().write_message(WantPiece {
        what: Fetchable::PrimeTts,
        wish: Some(SwitchVoice {
            voice: VoiceKind::PrimeTts,
            speaker: "bowen".to_owned(),
        }),
    });
    agree(&mut app);

    fetch_ended(&mut app, &kokoro, Ok(None));
    assert_eq!(reading_as(&app).0, VoiceKind::Qwen3);

    let prime = fetch_started(&app).expect("it was waiting");
    fetch_ended(&mut app, &prime, Ok(None));
    assert_eq!(reading_as(&app), (VoiceKind::PrimeTts, "bowen".to_owned()));
}

/// A speaker whose voice never arrived is not read with by fetching it
/// again for its own sake.
#[test]
fn a_speaker_picked_is_forgotten_once_their_voice_is_cancelled() {
    let mut app = voiceless();
    app.world_mut().write_message(WantPiece {
        what: Fetchable::PrimeTts,
        wish: Some(SwitchVoice {
            voice: VoiceKind::PrimeTts,
            speaker: "anchen".to_owned(),
        }),
    });
    agree(&mut app);
    let double = fetch_started(&app).expect("agreed to");
    cancel(&mut app, 0);
    fetch_ended(&mut app, &double, Err("stopped".to_owned()));

    let again = agreed(&mut app, Fetchable::PrimeTts).expect("started");
    fetch_ended(&mut app, &again, Ok(None));

    assert_eq!(reading_as(&app).0, VoiceKind::Qwen3);
}

/// The translator is asked by the thread already running, and the chapter
/// the pane stands open over is asked for at once.
#[test]
fn the_translator_is_used_as_soon_as_it_has_arrived() {
    let mut app = voiced(headless_app());
    without_translator(&mut app);
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character('e'));
    settle(&mut app);
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    let is_usable = |app: &App| {
        let speech = app.world().resource::<Speech>();
        speech.translator().is_usable()
    };
    assert!(!is_usable(&app));

    let double = agreed(&mut app, Fetchable::Translator).expect("started");
    fetch_ended(&mut app, &double, Ok(None));

    assert!(is_usable(&app));
    let jobs = app.world().resource::<Jobs>();
    assert!(jobs.for_chapter(0, JobKind::Translate).is_some());
}

/// A translator that arrives with no voice is used all the same: a voice
/// that failed to load leaves its thread translating.
#[test]
fn a_translator_that_arrives_with_no_voice_is_used() {
    let mut app = voiceless();
    without_translator(&mut app);
    read_text(&mut app, "今天天氣很好。你好世界。");
    press_key(&mut app, character('e'));
    settle(&mut app);
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    let double = agreed(&mut app, Fetchable::Translator).expect("started");
    fetch_ended(&mut app, &double, Ok(None));

    let speech = app.world().resource::<Speech>();
    assert!(speech.translator().is_usable());
    let jobs = app.world().resource::<Jobs>();
    assert!(jobs.for_chapter(0, JobKind::Translate).is_some());
    let equipment = app.world().resource::<Equipment>();
    assert_eq!(equipment.translator.lacking(), None);
}

/// On the frame a voice arrives it is already starting: nothing offers it
/// again in between. The voice's thread can fail within that frame, and a
/// failed voice is offered again unless its weights are on disk, so the test
/// puts a file there. The data directory is one for the whole process, so the
/// test runs in a process of its own.
#[test]
fn a_voice_that_has_arrived_is_not_offered_again() {
    in_own_process(
        "ui::book::pieces::tests::a_voice_that_has_arrived_is_not_offered_again",
        || {
            let mut app = voiceless();
            let double = agreed(&mut app, Fetchable::Qwen3).expect("it is fetched");
            let models = VoiceKind::Qwen3.fetched_models();
            std::fs::create_dir_all(&models).expect("the voice's directory");
            std::fs::write(models.join("model.safetensors"), b"").expect("the weights");

            let sent = double.says.send(Said::Ended(Ok(None)));
            sent.expect("the app hears it");
            for _ in 0..3 {
                app.update();
            }

            let _ = std::fs::remove_dir_all(data_dir());
            let journal = (app.world().resource::<crate::ui::chrome::toast::Toasts>()).journal();
            let offers = journal.iter().filter(|said| said.text == "沒有聲音");
            assert_eq!(offers.count(), 1, "offered again: {journal:?}");
        },
    );
}

/// A dictionary starts with nothing asked, goes on the list as the fetch it
/// came by, and is then refused a second time.
#[test]
fn a_dictionary_is_listed_as_soon_as_it_has_arrived() {
    let mut app = headless_app();
    let dir = temp_dir("piece-dictionary");
    run_command(&mut app, "fetch kangxi");
    settle(&mut app);
    assert!(!is_asking(&app));
    let double = fetch_started(&app).expect("it starts at once");

    fetch_ended(
        &mut app,
        &double,
        Ok(Some(staged_dictionary(&dir, "康熙字典"))),
    );

    let preferences = app.world().resource::<Preferences>();
    let last = preferences.settings().dictionaries.last();
    let listed = last.map(|row: &Shelved| (row.name.as_str(), row.fetched.as_deref()));
    assert_eq!(listed, Some(("康熙字典", Some("kangxi"))));
    run_command(&mut app, "fetch kangxi");
    settle(&mut app);
    assert!(fetch_started(&app).is_none());
    assert_eq!(task_rows(&app).len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_name_nothing_is_fetched_by_is_refused() {
    let mut app = headless_app();
    run_command(&mut app, "fetch espeak");
    settle(&mut app);
    assert!(!is_asking(&app));
    assert!(said(&app).is_some_and(|told| told.contains("espeak")));
}

/// What is asked for is named to a reader, never by the command line's
/// word for it.
#[test]
fn every_piece_has_a_name_of_its_own() {
    let _ = headless_app();
    let names = Fetchable::ALL.map(called);
    for (at, name) in names.iter().enumerate() {
        assert!(!name.contains("pieces."), "{name}");
        assert!(!names[..at].contains(name), "{name} twice");
        assert_ne!(Fetchable::ALL[at].about(), "");
        assert!(!Fetchable::ALL[at].about().contains("cli."), "{name}");
    }
}
