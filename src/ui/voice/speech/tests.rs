//! What the app holds of the thread, and what it makes of the replies.

use super::{Speech, SpeechDouble, VoiceState};
use crate::ui::test_harness::{
    headless_app, queue_text, settle, speech_double, touched, translate_text, voiced,
};
use crate::ui::voice::cache::{ClipCache, TranslationCache};

/// A batch nothing will answer for must leave nothing outstanding, or
/// every sentence in it is one the reader waits on for good: the queue
/// asks only while the thread is idle, and a row that never comes back
/// leaves it busy forever.
#[test]
fn an_abandoned_batch_leaves_no_sentence_outstanding() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。");
    assert!(
        speech_double(&app).asked().is_some(),
        "nothing was asked for"
    );

    speech_double(&app).abandoned("the device failed");
    settle(&mut app);

    assert!(
        speech_double(&app).asked().is_some(),
        "nothing was asked again, so the reader waits on it for good"
    );
}

/// burn panics rather than returns on some device failures, so a load
/// can end without a word about it. Saying nothing would leave the
/// voice loading forever on the machine that most needs to be told to
/// try `--cpu`.
#[test]
fn a_thread_that_dies_without_a_word_is_still_reported() {
    let mut app = headless_app();

    // The double holds the ends the thread would own, so dropping it
    // is exactly a thread that ended without saying anything.
    app.world_mut().remove_resource::<SpeechDouble>();
    settle(&mut app);

    let state = app.world().resource::<Speech>().state();
    assert!(
        matches!(state, VoiceState::Failed(_)),
        "a voice that will never load still reads as loading: {state:?}"
    );
}

/// A load that failed with a reason keeps the reason, which says more
/// than the channel closing behind it does.
#[test]
fn a_load_that_failed_keeps_what_it_said() {
    let mut app = headless_app();

    speech_double(&app).failed("no such directory");
    app.world_mut().remove_resource::<SpeechDouble>();
    settle(&mut app);

    let state = app.world().resource::<Speech>().state();
    let VoiceState::Failed(why) = state else {
        panic!("a failed load did not report: {state:?}");
    };
    assert!(why.contains("no such directory"), "{why}");
}

/// A thread that is gone stays gone, and saying so once is enough: every
/// frame that read it as news would rebuild everything drawn from the
/// voice and both caches, for as long as the session lasts.
#[test]
fn a_thread_that_has_gone_is_not_news_every_frame() {
    let mut app = headless_app();
    speech_double(&app).failed("no such directory");
    app.world_mut().remove_resource::<SpeechDouble>();
    settle(&mut app);
    settle(&mut app);

    let (voice, clips) = (touched::<Speech>(&app), touched::<ClipCache>(&app));
    settle(&mut app);

    assert_eq!(touched::<Speech>(&app), voice, "the voice was taken again");
    assert_eq!(touched::<ClipCache>(&app), clips, "the clips were taken");
}

/// An answer marks the cache it went into and no other, since each is
/// what a different part of the screen is rebuilt from.
#[test]
fn an_english_line_leaves_the_clips_untouched() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, "今天天氣很好。");
    assert!(speech_double(&app).asked().is_some(), "nothing was asked");
    settle(&mut app);
    let (clips, english) = (
        touched::<ClipCache>(&app),
        touched::<TranslationCache>(&app),
    );

    speech_double(&app).translated("今天天氣很好。", "The weather is fine today.");
    settle(&mut app);

    assert_ne!(touched::<TranslationCache>(&app), english, "nothing kept");
    assert_eq!(touched::<ClipCache>(&app), clips, "the clips were taken");
}
