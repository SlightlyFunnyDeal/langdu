//! The two jobs a saved article can have, its voice and its English.

use super::SAVED;
use crate::client::queue::job::Job;
use crate::client::queue::jobs::{JobKind, Jobs};

const OTHER: &str = "https://news.example/other";

fn queue(jobs: &mut Jobs, url: &str, kind: JobKind) {
    jobs.queue_saved(url, kind, "文章", vec!["世界。".to_owned()]);
}

fn order(jobs: &Jobs) -> Vec<(Option<&str>, JobKind)> {
    let rows = jobs.rows().iter();
    rows.map(|job| (job.saved_from(), job.kind())).collect()
}

/// A voice asked for after another article's English still goes before it,
/// behind the voices there already, and the open book's chapters before all.
#[test]
fn every_saved_voice_goes_before_any_saved_english() {
    let mut jobs = Jobs::default();
    for url in [SAVED, OTHER] {
        queue(&mut jobs, url, JobKind::Speak);
        queue(&mut jobs, url, JobKind::Translate);
    }
    jobs.queue(0, JobKind::Translate, "章", "你好。");

    assert_eq!(
        order(&jobs),
        [
            (None, JobKind::Translate),
            (Some(SAVED), JobKind::Speak),
            (Some(OTHER), JobKind::Speak),
            (Some(SAVED), JobKind::Translate),
            (Some(OTHER), JobKind::Translate),
        ]
    );
}

/// Both its jobs go with the article, and only its own.
#[test]
fn cancelling_an_article_takes_both_its_jobs() {
    let mut jobs = Jobs::default();
    for url in [SAVED, OTHER] {
        queue(&mut jobs, url, JobKind::Speak);
        queue(&mut jobs, url, JobKind::Translate);
    }

    jobs.cancel_saved(SAVED);

    assert_eq!(
        order(&jobs),
        [
            (Some(OTHER), JobKind::Speak),
            (Some(OTHER), JobKind::Translate),
        ]
    );
}

/// An article is counted once, whatever it has queued, and not at all once
/// nothing of it is left to run.
#[test]
fn an_article_is_under_way_once_while_any_of_it_is_to_run() {
    let mut jobs = Jobs::default();
    queue(&mut jobs, SAVED, JobKind::Speak);
    queue(&mut jobs, SAVED, JobKind::Translate);
    queue(&mut jobs, OTHER, JobKind::Speak);
    assert_eq!(jobs.saved_under_way().len(), 2);

    let voice = jobs.saved(SAVED, JobKind::Speak).map(Job::id);
    jobs.pause(voice.expect("a job"));
    assert!(jobs.saved_under_way().contains(SAVED));

    let english = jobs.saved(SAVED, JobKind::Translate).map(Job::id);
    jobs.pause(english.expect("a job"));
    assert!(!jobs.saved_under_way().contains(SAVED));
}
