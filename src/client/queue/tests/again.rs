//! A sentence whose English is asked for again: before everything else, once,
//! and at no cost to the English it has.

use super::{SAVED, WIDTH};
use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::queue::jobs::{JobKind, Jobs, Lead};
use crate::client::queue::kept::Kept;
use crate::client::voice::{TranslatorState, VoiceState};
use crate::common::batch::Batch;

const SENTENCE: &str = "你好。";

/// What a session keeps, with the English of [`SENTENCE`] in it.
fn caches() -> (ClipCache, TranslationCache) {
    let clips = ClipCache::on_disk(None, "voice".to_owned());
    let mut translations = TranslationCache::on_disk(None, "translator".to_owned());
    translations.insert(SENTENCE.to_owned(), "Hello.".to_owned());
    (clips, translations)
}

/// It goes before the chapter being read aloud, alone, though the cache holds
/// English for it already.
#[test]
fn a_sentence_asked_for_again_goes_before_the_reading() {
    let (clips, translations) = caches();
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "章", "你好。世界。");
    let reading = Lead {
        open: 0,
        is_reading: true,
        in_hand: 0,
    };

    jobs.retranslate(SENTENCE);

    let (_, batch) = jobs
        .next_batch(&kept, Some(reading), WIDTH)
        .expect("a batch");
    assert_eq!(batch, Batch::Retranslate(vec![SENTENCE.to_owned()]));
}

/// It is asked for once: with its pass over, whether or not that brought
/// anything, its job is gone and nothing is said to be done.
#[test]
fn it_is_asked_for_once_whatever_comes_back() {
    let (clips, translations) = caches();
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let mut jobs = Jobs::default();
    jobs.retranslate(SENTENCE);
    assert!(
        jobs.settle_pass(&kept).is_empty(),
        "done before it was asked"
    );
    let (id, batch) = jobs.next_batch(&kept, None, WIDTH).expect("a batch");
    jobs.started(id, batch.sentences().to_vec());
    assert!(jobs.is_retranslating(SENTENCE));

    assert_eq!(jobs.settle_pass(&kept), [] as [String; 0]);

    assert!(!jobs.is_retranslating(SENTENCE));
    assert!(jobs.rows().is_empty());
}

/// A key pressed twice asks once, and one asked for after a translator was
/// lost takes the place of the job that failed.
#[test]
fn one_job_stands_for_a_sentence_at_a_time() {
    let mut jobs = Jobs::default();
    jobs.retranslate(SENTENCE);
    let first = jobs.rows()[0].id();

    jobs.retranslate(SENTENCE);
    assert_eq!(jobs.rows().len(), 1);
    assert_eq!(jobs.rows()[0].id(), first);

    let kept = Kept {
        clips: &ClipCache::on_disk(None, "voice".to_owned()),
        translations: &TranslationCache::on_disk(None, "translator".to_owned()),
    };
    jobs.stop_unanswerable(&VoiceState::Ready, &TranslatorState::Absent, &kept);
    assert!(!jobs.is_retranslating(SENTENCE));
    jobs.retranslate(SENTENCE);

    assert_eq!(jobs.rows().len(), 1);
    assert!(jobs.is_retranslating(SENTENCE));
}

/// It is the open book's, so another book opened takes it off, and leaves a
/// saved article's.
#[test]
fn opening_another_book_takes_it_off() {
    let mut jobs = Jobs::default();
    jobs.queue_saved(SAVED, JobKind::Speak, "文章", vec!["世界。".to_owned()]);
    jobs.retranslate(SENTENCE);

    jobs.forget_open();

    assert!(!jobs.is_retranslating(SENTENCE));
    assert_eq!(jobs.rows().len(), 1);
}
