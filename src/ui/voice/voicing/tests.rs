//! A speaker picked while a session runs, against a doubled thread.

use std::path::PathBuf;

use crate::client::voice::{VoiceKind, VoiceState};
use bevy_app::App;

use super::{SwitchVoice, Voicing};
use crate::ui::book::export::Exports;
use crate::ui::queue::jobs::{JobStatus, Jobs};
use crate::ui::test_harness::{answer_speech, headless_app, queue_text, speech_double, voiced};
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::speech::Speech;

const SENTENCE: &str = "你好。";

fn pick(app: &mut App, voice: VoiceKind, speaker: &str) {
    app.world_mut().write_message(SwitchVoice {
        voice,
        speaker: speaker.to_owned(),
    });
    app.update();
}

/// A chapter spoken whole, its settings kept in a file of `text`; the
/// directory the file is in is the test's to remove.
fn filed_app(name: &str, text: &str) -> (App, PathBuf, PathBuf) {
    let dir = crate::ui::test_harness::temp_dir(name);
    std::fs::create_dir_all(&dir).expect("the directory");
    let file = dir.join("config.toml");
    std::fs::write(&file, text).expect("the file");
    let mut app = spoken_app();
    app.insert_resource(crate::ui::settings::Preferences::new(
        crate::ui::test_harness::fixture_settings(),
        Some(file.clone()),
        crate::ui::test_harness::harness_dictionaries(),
        crate::common::i18n::Locale::ZhHant,
        None,
    ));
    (app, dir, file)
}

fn status(app: &App) -> JobStatus {
    app.world().resource::<Jobs>().rows()[0].status()
}

/// A chapter spoken whole in one speaker.
fn spoken_app() -> App {
    let mut app = voiced(headless_app());
    queue_text(&mut app, SENTENCE);
    answer_speech(&mut app);
    app.update();
    assert_eq!(status(&app), JobStatus::Done);
    app
}

#[test]
fn another_speaker_of_the_loaded_model_reads_the_chapter_again_in_their_voice() {
    let mut app = spoken_app();

    pick(&mut app, VoiceKind::Qwen3, "serena");

    let world = app.world();
    assert_eq!(world.resource::<Speech>().speaker(), "serena");
    assert_eq!(world.resource::<Voicing>().speaker(), "serena");
    assert_eq!(world.resource::<Exports>().narrator.speaker, "serena");
    assert!(
        !world.resource::<ClipCache>().holds(SENTENCE),
        "the last voice's clip"
    );
    assert_ne!(
        status(&app),
        JobStatus::Done,
        "the chapter stayed in the last voice"
    );
    app.update();
    let asked = speech_double(&app)
        .request()
        .expect("the chapter asked again");
    assert_eq!(asked.speaker, "serena");
    assert_eq!(asked.batch.sentences(), vec![SENTENCE.to_owned()]);
}

#[test]
fn the_speaker_already_reading_changes_nothing() {
    let mut app = spoken_app();

    pick(
        &mut app,
        VoiceKind::Qwen3,
        VoiceKind::Qwen3.default_speaker(),
    );

    assert_eq!(status(&app), JobStatus::Done);
    assert!(app.world().resource::<ClipCache>().holds(SENTENCE));
}

/// A voice that failed to load has no thread to ask, so whoever is picked
/// next, the same speaker too, starts another. On the CPU, so that nothing
/// here opens a graphics device.
#[test]
fn a_speaker_picked_after_the_voice_failed_starts_it_again() {
    for speaker in ["serena", VoiceKind::Qwen3.default_speaker()] {
        let mut app = voiced(headless_app());
        let mut voicing = app.world_mut().resource_mut::<Voicing>();
        voicing.settings.cpu = true;
        voicing.fetched_at("no/such/voice".into());
        speech_double(&app).failed("refused");
        app.update();

        pick(&mut app, VoiceKind::Qwen3, speaker);

        let world = app.world();
        let state = world.resource::<Speech>().state();
        let is_as_it_was = matches!(state, VoiceState::Failed(why) if why == "refused");
        assert!(!is_as_it_was, "{speaker} is asked of a thread that ended");
        world.resource::<Voicing>().held.stop();
    }
}

/// A session started with `--voice` over a file naming another keeps the
/// file whole: the voice is written with the speaker, so the two agree at
/// the next start.
#[test]
fn a_pick_over_a_voice_from_the_command_line_writes_the_voice_too() {
    let (mut app, dir, file) =
        filed_app("voicing-file", "voice = \"kokoro\"\nspeaker = \"zf_002\"\n");

    pick(&mut app, VoiceKind::Qwen3, "serena");

    let (kept, _) = crate::client::settings::read(&file);
    assert_eq!(kept.voice, VoiceKind::Qwen3);
    assert_eq!(kept.speaker.as_deref(), Some("serena"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A session that left the second card asleep keeps a pick of Qwen3 for
/// the next start, which wakes it, and goes on reading in the voice it
/// has; that voice picked again takes the pick back.
#[test]
fn qwen3_picked_with_the_card_asleep_reads_from_the_next_start() {
    let (mut app, dir, file) = filed_app("voicing-asleep", "voice = \"kokoro\"\n");
    let kokoro = VoiceKind::Kokoro.default_speaker();
    let mut voicing = app.world_mut().resource_mut::<Voicing>();
    voicing.settings.voice = VoiceKind::Kokoro;
    voicing.settings.speaker = Some(kokoro.to_owned());
    voicing.card_asleep = true;

    pick(&mut app, VoiceKind::Qwen3, "serena");

    let (kept, _) = crate::client::settings::read(&file);
    assert_eq!(kept.voice, VoiceKind::Qwen3);
    assert_eq!(kept.speaker.as_deref(), Some("serena"));
    let world = app.world();
    assert_eq!(world.resource::<Voicing>().voice(), VoiceKind::Kokoro);
    assert_eq!(status(&app), JobStatus::Done, "the chapter was asked again");
    assert!(world.resource::<ClipCache>().holds(SENTENCE));
    let told = crate::ui::test_harness::said(&app);
    assert_eq!(told, Some(rust_i18n::t!("voice.next-start").as_ref()));

    pick(&mut app, VoiceKind::Kokoro, kokoro);

    let (kept, _) = crate::client::settings::read(&file);
    assert_eq!(kept.voice, VoiceKind::Kokoro, "the pick was not taken back");
    let _ = std::fs::remove_dir_all(dir);
}
