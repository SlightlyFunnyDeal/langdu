//! The queue driven the way a frontend drives it, with the caches answering.

mod again;
mod saved;

use std::fmt::Write;

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::fixtures::{FIXTURE_SAMPLES, fixture_spoken, fixture_tone};
use crate::client::queue::job::sentences_of;
use crate::client::queue::jobs::{Job, JobKind, JobStatus, Jobs, Lead};
use crate::client::queue::kept::Kept;
use crate::client::voice::{TranslatorState, VoiceState};

/// More sentences than the cache keeps in memory.
const SENTENCES: usize = 70;

/// Rows one pass carries.
const WIDTH: usize = 8;

/// The page a saved article was read from.
const SAVED: &str = "https://news.example/saved";

/// Far more passes than the chapter needs, so a queue that never finishes
/// fails the test rather than hanging it.
const PATIENCE: usize = 100;

/// With no directory behind it the cache forgets the oldest clips it holds,
/// and a sentence it forgot must not be asked for again: the job finishes
/// rather than walking the chapter forever.
#[test]
fn a_chapter_longer_than_memory_finishes_with_no_cache_directory() {
    let text = (0..SENTENCES).fold(String::new(), |mut text, at| {
        let _ = write!(text, "第{at}句。");
        text
    });
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "章", &text);
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    let tone = fixture_tone(FIXTURE_SAMPLES, 440.0);

    let mut passes = 0;
    loop {
        let kept = Kept {
            clips: &clips,
            translations: &translations,
        };
        jobs.settle_pass(&kept);
        let Some((id, batch)) = jobs.next_batch(&kept, None, WIDTH) else {
            break;
        };
        let asked = batch.sentences().to_vec();
        jobs.started(id, asked.clone());
        for sentence in asked {
            clips.insert(sentence, fixture_spoken(&tone));
        }
        passes += 1;
        assert!(passes < PATIENCE, "the queue asked again for what it had");
    }

    assert_eq!(jobs.rows()[0].status(), JobStatus::Done);
}

/// A chapter the cache already answers for has nothing to ask, so it must
/// not stand in front of one that does: the queue would hand the voice an
/// empty batch every time it was idle, and nothing behind it would run.
#[test]
fn a_chapter_the_cache_answers_for_does_not_hold_up_the_next() {
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "一", "你好。");
    jobs.queue(1, JobKind::Speak, "二", "世界。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    clips.insert(
        "你好。".to_owned(),
        fixture_spoken(&fixture_tone(FIXTURE_SAMPLES, 440.0)),
    );
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };

    let (id, batch) = jobs.next_batch(&kept, None, WIDTH).expect("a batch");

    assert_eq!(jobs.job(id).and_then(Job::chapter), Some(1));
    assert_eq!(batch.sentences(), vec!["世界。".to_owned()]);
}

/// Asking again for a chapter finished whole changes nothing, or pressing
/// play on it would finish it a second time and say so twice.
#[test]
fn a_chapter_finished_whole_is_not_woken() {
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "一", "你好。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    clips.insert(
        "你好。".to_owned(),
        fixture_spoken(&fixture_tone(FIXTURE_SAMPLES, 440.0)),
    );
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    assert_eq!(jobs.settle_pass(&kept), vec!["一".to_owned()]);

    jobs.wake(0, JobKind::Speak);

    assert_eq!(jobs.rows()[0].status(), JobStatus::Done);
    assert!(jobs.settle_pass(&kept).is_empty(), "it finished again");
}

fn spoken(clips: &mut ClipCache, sentence: &str) {
    clips.insert(
        sentence.to_owned(),
        fixture_spoken(&fixture_tone(FIXTURE_SAMPLES, 440.0)),
    );
}

/// A saved article's job stands apart from the open book's chapter 0: it is
/// not found as that chapter, nor put back to work when that chapter is.
#[test]
fn a_saved_article_is_not_the_open_books_chapter() {
    let mut jobs = Jobs::default();
    jobs.queue_saved(SAVED, JobKind::Speak, "文章", sentences_of("世界。"));
    jobs.queue(0, JobKind::Speak, "一", "你好。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    spoken(&mut clips, "你好。");
    spoken(&mut clips, "世界。");
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    jobs.settle_pass(&kept);

    jobs.revive_finished(Some(0), JobKind::Speak);

    let chapter = jobs.for_chapter(0, JobKind::Speak).expect("chapter 0");
    assert_eq!(chapter.title(), "一");
    assert_eq!(chapter.status(), JobStatus::Waiting);
    let saved = jobs.rows().iter().find(|job| job.chapter().is_none());
    assert_eq!(saved.map(Job::status), Some(JobStatus::Done));
}

/// Opening another book drops its chapters' jobs but keeps a saved
/// article's, and the pass that article had in flight still settles.
#[test]
fn opening_another_book_keeps_a_saved_article_and_its_pass() {
    let mut jobs = Jobs::default();
    jobs.queue_saved(SAVED, JobKind::Speak, "文章", sentences_of("世界。"));
    jobs.queue(0, JobKind::Speak, "一", "你好。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    spoken(&mut clips, "你好。");
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let (id, batch) = jobs.next_batch(&kept, None, WIDTH).expect("a batch");
    jobs.started(id, batch.sentences().to_vec());

    jobs.forget_open();

    assert_eq!(jobs.rows().len(), 1);
    assert_eq!(jobs.running(), Some(id));
    spoken(&mut clips, "世界。");
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    assert_eq!(jobs.settle_pass(&kept), vec!["文章".to_owned()]);
}

/// The reading's own chapter still goes first, and a saved article is asked
/// from its start rather than from the sentence in hand on the open page.
#[test]
fn a_saved_article_waits_for_the_reading_and_starts_at_its_start() {
    let mut jobs = Jobs::default();
    jobs.queue_saved(SAVED, JobKind::Speak, "文章", sentences_of("一。二。"));
    jobs.queue(0, JobKind::Speak, "章", "甲。乙。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    let lead = |is_reading| Lead {
        open: 0,
        is_reading,
        in_hand: 1,
    };

    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let (reading, _) = jobs
        .next_batch(&kept, Some(lead(true)), 1)
        .expect("a batch");
    spoken(&mut clips, "甲。");
    spoken(&mut clips, "乙。");
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let (saved, batch) = jobs
        .next_batch(&kept, Some(lead(false)), 1)
        .expect("a batch");

    assert_eq!(jobs.job(reading).and_then(Job::chapter), Some(0));
    assert_eq!(jobs.job(saved).and_then(Job::chapter), None);
    assert_eq!(batch.sentences(), vec!["一。".to_owned()]);
}

/// A chapter queued after a saved article still goes before it: an
/// article's voice waits behind the open book's work, so a book read aloud
/// has its next chapter ready at the boundary.
#[test]
fn a_chapter_queued_later_goes_before_a_saved_article() {
    let mut jobs = Jobs::default();
    jobs.queue_saved(SAVED, JobKind::Speak, "文章", sentences_of("世界。"));
    jobs.queue(1, JobKind::Speak, "二", "你好。");
    let clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };
    let reading = Lead {
        open: 0,
        is_reading: true,
        in_hand: 0,
    };

    let (id, _) = jobs
        .next_batch(&kept, Some(reading), WIDTH)
        .expect("a batch");

    assert_eq!(jobs.job(id).and_then(Job::chapter), Some(1));
}

/// A pass given up on because the voice changed stumbled on nothing: were
/// it settled, two switches would mark its sentences as ones the voice
/// cannot say, and the queue would never ask for them again.
#[test]
fn a_pass_interrupted_by_a_switch_is_asked_for_again() {
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "一", "你好。");
    let clips = ClipCache::on_disk(None, "voice".to_owned());
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    let kept = Kept {
        clips: &clips,
        translations: &translations,
    };

    for _ in 0..3 {
        let (id, batch) = jobs.next_batch(&kept, None, WIDTH).expect("a batch");
        assert_eq!(batch.sentences(), vec!["你好。".to_owned()]);
        jobs.started(id, batch.sentences().to_vec());
        jobs.interrupt();
        assert_eq!(jobs.running(), None);
        assert_eq!(jobs.rows()[0].status(), JobStatus::Waiting);
    }
}

/// A voice that would not load fails what it would have spoken and leaves
/// a translation to the translator, which still answers.
#[test]
fn a_failed_voice_fails_only_what_it_would_speak() {
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "讀", "今天天氣很好。");
    jobs.queue(0, JobKind::Translate, "譯", "今天天氣很好。");

    let voice = VoiceState::Failed("沒有聲音".to_owned());
    let kept = Kept {
        clips: &ClipCache::on_disk(None, "voice".to_owned()),
        translations: &TranslationCache::on_disk(None, "translator".to_owned()),
    };
    let stopped = jobs.stop_unanswerable(&voice, &TranslatorState::Usable, &kept);

    assert_eq!(stopped.failed, ["讀"]);
    assert!(stopped.finished.is_empty(), "{stopped:?}");
}

/// A saved book brings its own audio, so with no voice a chapter it speaks
/// whole is done, and only one short of a sentence fails.
#[test]
fn what_is_answered_already_needs_no_voice() {
    let mut jobs = Jobs::default();
    jobs.queue(0, JobKind::Speak, "全", "今天天氣很好。你好。");
    jobs.queue(1, JobKind::Speak, "缺", "今天天氣很好。他也好。");
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    for sentence in ["今天天氣很好。", "你好。"] {
        let tone = fixture_tone(FIXTURE_SAMPLES, 440.0);
        clips.insert(sentence.to_owned(), fixture_spoken(&tone));
    }
    let kept = Kept {
        clips: &clips,
        translations: &TranslationCache::on_disk(None, "translator".to_owned()),
    };
    let voice = VoiceState::Failed("沒有聲音".to_owned());

    let stopped = jobs.stop_unanswerable(&voice, &TranslatorState::Usable, &kept);

    assert_eq!(stopped.finished, ["全"]);
    assert_eq!(stopped.failed, ["缺"]);
    let states: Vec<_> = jobs.rows().iter().map(Job::status).collect();
    assert_eq!(states, [JobStatus::Done, JobStatus::Failed]);
    assert!(!jobs.has_unanswerable(&voice, &TranslatorState::Usable));
}
