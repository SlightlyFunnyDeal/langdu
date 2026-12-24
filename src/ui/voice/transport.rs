//! Reading aloud: which sentence the voice is on, and what the keys do to
//! it.
//!
//! What a key asks for and what fulfils it are apart. A key sets which
//! sentence is wanted; [`super::feeding::feed_player`] is what turns that into a clip in
//! the sink, since the clip may not have been synthesized yet and the wait
//! is not the keystroke's to hold.

use crate::client::settings::Speed;
use std::ops::Range;
use std::time::Duration;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};

use crate::common::clip::Mark;
use crate::common::command::{Args, Outcome};
use crate::ui::book::library::{Landing, Library};
use crate::ui::queue::jobs::JobKind;
use crate::ui::queue::queueing::Queue;
use crate::ui::reading::navigate::{Focus, Focused, neighbouring_sentence};
use crate::ui::reading::page::View;
use crate::ui::reading::state::Reading;
use crate::ui::voice::feeding::sentence_beside;
use crate::ui::voice::following::Following;
use crate::ui::voice::playback::{Clip, Player, Playing, Progress};
use crate::ui::voice::resting::Rests;
use crate::ui::voice::timeline::Spoken;
use rust_i18n::t;

/// How far ahead of a word's reckoned start carrying on from it begins,
/// in time as heard: the reckoning is an estimate, and the end of the word
/// before is better heard than the start of this one lost.
const LEAD_IN: Duration = Duration::from_millis(150);

/// The rate a clip with nothing said in it is played at, any being silent.
const SILENT_RATE: u32 = 24_000;

/// Where in its sentence a reading begins.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// At its start.
    #[default]
    Start,
    /// At the word starting at this byte, which a reader pointed at.
    Word(usize),
    /// At its start, once the pictures before it were shown: a chapter the
    /// voice read on into opens on them.
    Pictures,
}

impl Entry {
    /// At the word in focus, or at the start where none is.
    fn at(word: Option<Range<usize>>) -> Self {
        word.map_or(Self::Start, |word| Self::Word(word.start))
    }
}

/// Which sentence is being read aloud, and whether it is holding.
#[derive(Debug, Default, Resource)]
pub struct Transport {
    sentence: Option<usize>,
    paused: bool,
    /// Where that sentence is begun, until its clip is in the sink.
    entry: Entry,
}

impl Transport {
    /// Whether a reading is under way, held or not.
    pub const fn is_reading(&self) -> bool {
        self.sentence.is_some()
    }

    /// Whether it is holding where it stopped.
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Which sentence is being read aloud, held or not.
    ///
    /// What the queue leads its next batch with, so that a reader who has
    /// jumped is not queued behind a walk that started at the top of the
    /// chapter.
    pub const fn reading_from(&self) -> Option<usize> {
        self.sentence
    }

    /// Whether the voice is actually reading on. The sentence keys mean
    /// the voice while it is and the focus while it is not, which is what
    /// lets a held reading be moved by looking somewhere else.
    pub const fn is_sounding(&self) -> bool {
        self.is_reading() && !self.paused
    }

    /// Whether the pictures before the sentence are to be shown, once its
    /// clip is there to follow them.
    pub fn is_awaiting_pictures(&self) -> bool {
        self.entry == Entry::Pictures
    }

    /// The sentence being read aloud; none where the reading is held, which
    /// [`sentence_in_hand`](Self::sentence_in_hand) still counts.
    pub fn sounding_from(&self) -> Option<usize> {
        self.reading_from().filter(|_| self.is_sounding())
    }

    /// The sentence anything about "this one" means: where the voice
    /// stands while a reading is under way, and the focus otherwise.
    ///
    /// Held counts as under way. A reader who has just heard something
    /// wrong and stopped it is still pointing at what they heard, not at
    /// wherever their eye has wandered since.
    ///
    /// One rule, because three things ask it - the keys that name a
    /// sentence, the pane that shows one, and the batch that leads with
    /// one - and a reader would notice them disagreeing.
    pub fn sentence_in_hand(&self, focused: &Focused) -> Option<usize> {
        self.reading_from().or_else(|| focused.sentence_index())
    }
}

/// The transport, and everything a change to it reaches.
#[derive(SystemParam)]
pub struct Voice<'w> {
    transport: ResMut<'w, Transport>,
    player: Res<'w, Player>,
    playing: ResMut<'w, Playing>,
    progress: ResMut<'w, Progress>,
}

impl Voice<'_> {
    /// Which sentence is being read aloud, held or not.
    pub fn reading_from(&self) -> Option<usize> {
        self.transport.reading_from()
    }

    /// Whether the sink is being fed, which a reading held is not.
    pub fn is_paused(&self) -> bool {
        self.transport.is_paused()
    }

    /// Ends the reading where it stands.
    pub fn stop(&mut self) {
        self.seek(None);
    }

    /// Which sentence the sink is being fed, and how long it sounds for.
    pub fn playing(&self) -> &Playing {
        &self.playing
    }

    /// Starts `clip` for `span` at `speed`, which is the whole of what
    /// feeding does. What it sounds for is its length over the speed, and
    /// its marks fall as much sooner, which is what the word being spoken
    /// is placed against. It is left before and after as `rests` says.
    pub fn play(&mut self, span: Range<usize>, clip: Clip, speed: Speed, rests: Rests) {
        let factor = speed.factor();
        let sounds_for = clip.duration().div_f32(factor);
        let marks = clip.marks.iter().map(|mark| Mark {
            byte: mark.byte,
            millis: (mark.millis as f32 / factor) as u32,
        });
        let marks = marks.collect();
        self.player.play(clip, factor, rests.around(sounds_for));
        self.playing.started(span, sounds_for, marks, rests);
        self.progress.reach(Duration::ZERO);
    }

    /// Shows the pictures of `rests` with no sentence among them.
    pub fn rest(&mut self, rests: Rests) {
        let nothing_said = Clip {
            samples: Vec::new(),
            sample_rate: SILENT_RATE,
            marks: Vec::new(),
        };
        self.player
            .play(nothing_said, 1.0, rests.around(Duration::ZERO));
        self.playing.resting(rests);
        self.progress.reach(Duration::ZERO);
    }

    /// Whether a picture is being rested on.
    fn is_on_picture(&self) -> bool {
        self.playing.picture_at(self.progress.reached()).is_some()
    }

    /// Moves the voice to a word reckoned to start at `start` in the clip
    /// in the sink, a [`LEAD_IN`] ahead of it.
    pub fn begin_at(&mut self, start: Duration) {
        let begun = self.playing.lead() + start.saturating_sub(LEAD_IN);
        self.player.seek(begun);
        self.progress.reach(begun);
    }

    /// The sentence a command about "this one" means, which is
    /// [`Transport::sentence_in_hand`].
    pub fn sentence_in_hand(&self, focused: &Focused) -> Option<usize> {
        self.transport.sentence_in_hand(focused)
    }

    /// Reads from the start of `sentence` onward, or stops where `None` is
    /// given.
    pub fn seek(&mut self, sentence: Option<usize>) {
        self.enter(sentence, Entry::Start);
    }

    /// The same, the first sentence begun where `entry` says.
    pub fn enter(&mut self, sentence: Option<usize>, entry: Entry) {
        self.transport.sentence = sentence;
        self.transport.paused = false;
        self.transport.entry = entry;
        self.restart();
    }

    /// Where the sentence about to be fed is begun, answered once: fed
    /// again, it is begun at its start.
    pub fn take_entry(&mut self) -> Entry {
        // Looked at first, since taking marks the transport changed.
        if self.transport.entry == Entry::Start {
            return Entry::Start;
        }
        std::mem::take(&mut self.transport.entry)
    }

    /// Empties the sink without moving the reading, so that the sentence
    /// being read is fed again once the cache holds another clip of it.
    pub fn restart(&mut self) {
        self.player.stop();
        self.playing.stopped();
    }

    /// Holds the reading where it stands, the sink with it.
    pub fn pause(&mut self) {
        self.transport.paused = true;
        self.player.pause();
    }

    fn resume(&mut self) {
        self.transport.paused = false;
        self.player.resume();
    }
}

/// Holds the voice, and lands the focus on the word being spoken, or the
/// start of its sentence before a word of it is placed.
///
/// The focus moves as a [`Landing`], later in the frame, rather than here:
/// the queue a key reaches beside this reads the focus.
#[derive(SystemParam)]
pub struct Pausing<'w> {
    voice: Voice<'w>,
    spoken: Res<'w, Spoken>,
    landing: ResMut<'w, Landing>,
}

impl Pausing<'_> {
    /// Whether the voice is reading on, which a pause would hold.
    pub fn is_sounding(&self) -> bool {
        self.voice.transport.is_sounding()
    }

    /// Holds the voice and leaves the focus where it is: what a tap on a
    /// word does, the word tapped being where the reader looks.
    pub fn hold(&mut self) {
        self.voice.pause();
    }

    /// Holds the voice and lands the focus on what it was saying.
    pub fn pause(&mut self) {
        self.voice.pause();
        let spoken = self.spoken.word().or_else(|| self.spoken.sentence());
        // A chapter's own landing, pending in the frame the voice crossed
        // into it, is not to be overwritten.
        if let (Some(spoken), Landing::Nothing) = (spoken, &*self.landing) {
            *self.landing = Landing::At(spoken.start);
        }
    }

    /// Carries on, from `word` if it is not the word the voice stopped on:
    /// at once where the clip in the sink places it, and as the sentence is
    /// fed where there is none, its clip yet to come or a card's word
    /// having taken its place.
    fn carry_on(&mut self, word: Option<Range<usize>>) {
        if self.voice.playing.span().is_none() {
            self.voice.transport.entry = Entry::at(word);
        } else {
            let moved = word.filter(|word| self.spoken.word() != Some(word));
            if let Some(start) = moved.and_then(|word| self.spoken.start_of(word.start)) {
                self.voice.begin_at(start);
            }
        }
        self.voice.resume();
    }
}

/// The space bar: start reading, hold, or carry on.
///
/// Reading starts at the word in focus. Holding is a [`Pausing`], so
/// carrying on finds the focus on the word the voice stopped on and resumes
/// there. A focus the reader has since moved says "from here" without a
/// second key: the voice carries on from that word, in this sentence or in
/// another.
///
/// On a picture the voice turned to, or waits on for the chapter's first
/// clip, it holds and carries on without the focus, which would turn the
/// page back to the text. A focus moved during that wait is still heeded.
///
/// Starting or carrying on also asks for the open chapter, ahead of
/// whatever else is queued and whatever a reader paused about bulk work:
/// pressing play is asking to hear something now.
pub fn toggle_playback(
    _: In<Args>,
    (focused, mut pausing): (Focused, Pausing),
    (mut following, view): (ResMut<Following>, Res<View>),
    mut queue: Queue,
) -> Outcome {
    let is_resting = pausing.voice.is_on_picture() && following.is_showing(&view);
    let is_awaited = pausing.voice.transport.is_awaiting_pictures() && focused.is_at_start();
    let is_on_picture = is_resting || is_awaited;
    following.follow_again();
    let wanted = focused.sentence_index();
    let word = focused.word_span();
    let voice = &mut pausing.voice;
    match (voice.transport.sentence, voice.transport.paused) {
        (None, _) => {
            if let Some(sentence) = wanted {
                voice.enter(Some(sentence), Entry::at(word));
                queue.want_open_chapter(JobKind::Speak);
            }
        }
        (Some(_), false) if is_on_picture => pausing.hold(),
        (Some(_), false) => pausing.pause(),
        (Some(current), true) => {
            match wanted {
                _ if is_on_picture => voice.resume(),
                Some(wanted) if wanted != current => {
                    voice.enter(Some(wanted), Entry::at(word));
                }
                _ => pausing.carry_on(word),
            }
            queue.want_open_chapter(JobKind::Speak);
        }
    }
    Outcome::Done
}

/// Reads the sentence in hand again from its start: the one being read,
/// or the one in focus. One never spoken is spoken, as play speaks it.
pub fn replay_sentence(
    _: In<Args>,
    (focused, mut voice): (Focused, Voice),
    mut following: ResMut<Following>,
    mut queue: Queue,
) -> Outcome {
    let Some(sentence) = voice.sentence_in_hand(&focused) else {
        return Outcome::refused(t!("replay.nothing"));
    };
    following.follow_again();
    voice.seek(Some(sentence));
    queue.want_open_chapter(JobKind::Speak);
    Outcome::Done
}

/// Moves on a sentence.
pub fn seek_to_next_sentence(
    _: In<Args>,
    library: Library,
    focus: ResMut<Focus>,
    voice: Voice,
    following: ResMut<Following>,
) -> Outcome {
    step_sentence(library, focus, voice, following, true)
}

/// Moves back a sentence.
pub fn seek_to_previous_sentence(
    _: In<Args>,
    library: Library,
    focus: ResMut<Focus>,
    voice: Voice,
    following: ResMut<Following>,
) -> Outcome {
    step_sentence(library, focus, voice, following, false)
}

/// A sentence on or back, which is the voice's place while a reading is
/// sounding and the reader's own otherwise.
///
/// The voice takes it because moving the focus there instead would leave
/// the reading where it was, and a reader asking for the next sentence
/// while one is being read aloud is asking to hear it.
fn step_sentence(
    mut library: Library,
    mut focus: ResMut<Focus>,
    mut voice: Voice,
    mut following: ResMut<Following>,
    onward: bool,
) -> Outcome {
    if let Some(current) = voice.transport.sounding_from() {
        if let Some(wanted) = sentence_beside(&mut library, current, onward) {
            following.follow_again();
            voice.seek(Some(wanted));
        }
        return Outcome::Done;
    }
    if let Some(index) = focus.index() {
        match neighbouring_sentence(library.reading(), index, onward) {
            Some(moved) => focus.move_to(moved),
            None => {
                let _ = library.cross_by_sentence(onward);
            }
        }
    }
    Outcome::Done
}

/// A new text is not the one being read aloud.
pub fn reset_transport(
    reading: Res<Reading>,
    mut landing: ResMut<Landing>,
    mut voice: Voice,
    mut following: ResMut<Following>,
) {
    if !reading.is_changed() || reading.is_reread() || !voice.transport.is_reading() {
        return;
    }
    following.follow_again();
    // Unless the reading is what opened it, which would stop a voice at
    // the very boundary it just crossed.
    if !landing.took_the_reading_across() {
        voice.seek(None);
    }
}

#[cfg(test)]
mod tests;
