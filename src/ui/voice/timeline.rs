//! Which word is being spoken, as the page draws it.
//!
//! Where a word falls in a clip is the shared reckoning, by the clip's
//! marks or by estimate; what is here is the reading it is kept level
//! with.

use std::ops::Range;
use std::time::Duration;

use crate::common::timeline::WordTimeline;
use bevy_ecs::prelude::{Res, ResMut, Resource};

use crate::ui::reading::state::Reading;
use crate::ui::voice::playback::{Playing, Progress};

/// What the voice is reading, as the page draws it.
#[derive(Debug, Default, Resource)]
pub struct Spoken {
    word: Option<Range<usize>>,
    timeline: Option<WordTimeline>,
}

impl Spoken {
    /// The sentence being read aloud.
    pub fn sentence(&self) -> Option<&Range<usize>> {
        self.timeline.as_ref().map(WordTimeline::sentence)
    }

    /// The word within it the voice is reckoned to have reached.
    pub const fn word(&self) -> Option<&Range<usize>> {
        self.word.as_ref()
    }

    /// Where the voice is reckoned to reach the word starting at `byte`,
    /// in the sentence in the sink.
    pub fn start_of(&self, byte: usize) -> Option<Duration> {
        self.timeline.as_ref()?.start_of(byte)
    }
}

/// Keeps [`Spoken`] level with the sink.
pub fn follow_words(
    reading: Res<Reading>,
    playing: Res<Playing>,
    progress: Res<Progress>,
    mut spoken: ResMut<Spoken>,
) {
    if playing.span() != spoken.sentence() {
        spoken.timeline = timeline_for(&reading, &playing);
        spoken.word = None;
    }
    let reached = spoken
        .timeline
        .as_ref()
        .and_then(|timeline| timeline.word_at(progress.reached().saturating_sub(playing.lead())));
    if reached != spoken.word {
        spoken.word = reached;
    }
}

/// Where each word falls in the clip `playing` was handed.
pub fn timeline_for(reading: &Reading, playing: &Playing) -> Option<WordTimeline> {
    let span = playing.span()?;
    let document = reading.document();
    let index = document.sentence_at(span.start)?;
    let sentence = document.sentences().get(index)?;
    let clip = playing.duration();
    Some(if playing.marks().is_empty() {
        WordTimeline::new(reading.reader(), document, sentence, clip)
    } else {
        WordTimeline::marked(document, sentence, playing.marks(), clip)
    })
}
