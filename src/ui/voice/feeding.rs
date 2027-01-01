//! What fulfils a reading: the wanted sentence turned into a clip in the
//! sink, and a finished clip carried on to the next sentence.
//!
//! Apart from the keys that ask, because the wait between the two is not
//! the keystroke's to hold: the sentence a reader asked for may not have
//! been synthesized yet, and what puts it in the sink is whatever notices
//! that it has been.

use bevy_ecs::prelude::{MessageReader, MessageWriter, Res, ResMut};
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::common::command::Outcome;
use crate::ui::book::library::Library;
use crate::ui::book::pieces::WantPiece;
use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::state::Reading;
use crate::ui::reading::welcome::Equipment;
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::drills::Drills;
use crate::ui::voice::playback::ClipFinished;
use crate::ui::voice::resting::Resting;
use crate::ui::voice::speech::{Speech, VoiceState};
use crate::ui::voice::timeline::timeline_for;
use crate::ui::voice::transport::{Entry, Voice};

/// Carries a reading on to the next sentence, or over the same one again
/// while it loops, and stops it at the end of the text.
pub fn advance_reading(
    mut finished: MessageReader<ClipFinished>,
    drills: Res<Drills>,
    mut library: Library,
    mut voice: Voice,
) {
    if finished.read().count() == 0 {
        return;
    }
    let Some(current) = voice.reading_from() else {
        return;
    };
    // A chapter that is only a picture has no sentence to go over again.
    if drills.is_looping() && library.reading().sentence_span(current).is_some() {
        voice.seek(Some(current));
        return;
    }
    let next = sentence_beside(&mut library, current, true);
    // Going on, a first sentence is the next chapter's.
    let entry = match next {
        Some(0) => Entry::Pictures,
        _ => Entry::Start,
    };
    voice.enter(next, entry);
}

/// The sentence on or back from `current`, carrying the reading over at a
/// chapter's edge: going on, to the first sentence of the chapter after,
/// which has none where it is only a picture; going back, to the last
/// holding a word before it. None at the book's own ends.
///
/// A novel is one piece, so the end of a chapter is not the end of the
/// reading while there is a chapter after it.
pub fn sentence_beside(library: &mut Library, current: usize, onward: bool) -> Option<usize> {
    let beside = if onward {
        current.checked_add(1)
    } else {
        current.checked_sub(1)
    };
    if let Some(beside) = beside.filter(|at| library.reading().sentence_span(*at).is_some()) {
        return Some(beside);
    }
    match library.carry_reading_across(onward) {
        Outcome::Done if onward => Some(0),
        Outcome::Done => library.reading().last_worded_sentence(),
        Outcome::Refused(_) => None,
    }
}

/// What a reading comes to where its next sentence has no clip and no voice
/// will speak one.
#[derive(SystemParam)]
pub struct Voiceless<'w> {
    speech: Res<'w, Speech>,
    equipment: Res<'w, Equipment>,
    wants: MessageWriter<'w, WantPiece>,
    toasts: ResMut<'w, Toasts>,
}

impl Voiceless<'_> {
    /// Ends the reading `voice` is on, unless a voice is there or loading: asks
    /// to download one that is missing, and says why another would not load.
    fn give_up(&mut self, voice: &mut Voice) {
        let VoiceState::Failed(why) = self.speech.state() else {
            return;
        };
        voice.stop();
        match self.equipment.voice.lacking() {
            Some(what) => {
                self.wants.write(WantPiece::of(what));
            }
            None => self.toasts.warn(t!("voice.failed", message = why)),
        }
    }
}

/// Puts the wanted sentence in the sink once it has been synthesized, at
/// the speed set as it starts: a speed changed while it sounds is the next
/// sentence's, and so is a drill. With no voice to synthesize it, the reading
/// stops there.
///
/// A chapter with no sentence is rested on for its pictures, and with none
/// is as good as finished: waiting there would stop the reading for good.
pub fn feed_player(
    (reading, preferences): (Res<Reading>, Res<Preferences>),
    resting: Resting,
    mut cache: ResMut<ClipCache>,
    (mut voice, mut voiceless): (Voice, Voiceless),
    mut finished: MessageWriter<ClipFinished>,
) {
    if voice.is_paused() {
        return;
    }
    let Some(wanted) = voice.reading_from() else {
        return;
    };
    if reading.document().sentences().is_empty() && !voice.playing().is_sounding() {
        let rests = resting.alone();
        if rests.is_empty() {
            finished.write(ClipFinished);
        } else {
            voice.rest(rests);
        }
    }
    let Some(span) = reading.sentence_span(wanted) else {
        return;
    };
    if voice.playing().span() == Some(&span) {
        return;
    }

    // Asked before reaching, because reaching reads the clip directory
    // and takes the cache mutably — sixty times a second, for the whole
    // wait on a sentence the queue has yet to reach.
    let sentence = reading.word(&span);
    if !cache.holds(sentence) {
        voiceless.give_up(&mut voice);
        return;
    }
    let Some(clip) = cache.get(sentence) else {
        return;
    };

    let speed = preferences.settings().speed;
    let entry = voice.take_entry();
    voice.play(span, clip, speed, resting.around(wanted, entry));
    if let Entry::Word(byte) = entry
        && let Some(timeline) = timeline_for(&reading, voice.playing())
        && let Some(start) = timeline.start_of(byte)
    {
        voice.begin_at(start);
    }
}

#[cfg(test)]
mod tests {
    use crate::client::settings::{Setting, Speed};
    use crate::common::clip::{Mark, Spoken};
    use crate::ui::chrome::toast::Toasts;
    use crate::ui::queue::jobs::Jobs;
    use crate::ui::test_harness::{
        answer_speech, chapter, fixture_book, fixture_spoken, headless_app, headless_book_app,
        is_asking, queue_text, read_text, settle, speech_double, voiced, without_voice,
    };
    use bevy_app::App;
    use bevy_input::keyboard::Key;
    use plurimus::input::KeyModifiers;
    use plurimus::testing::press_key_with;
    use plurimus::testing::{character, press_key};
    use std::time::Duration;

    use crate::ui::settings::Preferences;
    use crate::ui::voice::cache::ClipCache;
    use crate::ui::voice::playback::{Player, Playing};
    use crate::ui::voice::timeline::Spoken as Marked;
    use crate::ui::voice::transport::Transport;

    const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

    fn transport(app: &bevy_app::App) -> &Transport {
        app.world().resource::<Transport>()
    }

    #[test]
    fn a_finished_sentence_carries_on_to_the_next() {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        press_key(&mut app, character(' '));
        answer_speech(&mut app);

        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);

        assert_eq!(transport(&app).reading_from(), Some(1));
    }

    /// With no voice a reading has nothing to wait for: it stops, asks to
    /// download the voice, and queues nothing that could only fail.
    #[test]
    fn a_reading_with_no_voice_asks_to_download_it() {
        let mut app = headless_app();
        without_voice(&mut app);
        read_text(&mut app, TWO_SENTENCES);

        press_key(&mut app, character(' '));
        settle(&mut app);

        assert!(is_asking(&app), "it did not ask");
        assert_eq!(transport(&app).reading_from(), None);
        assert!(app.world().resource::<Jobs>().rows().is_empty());
    }

    /// A saved book plays the audio it brought with no voice there, and the
    /// chapter after it, which brought none, is not queued to fail.
    #[test]
    fn a_reading_with_no_voice_plays_what_is_kept_and_stops_there() {
        let book = fixture_book(&["今天天氣很好。", "你好世界。"]);
        let mut app = headless_book_app(Some(book));
        without_voice(&mut app);
        let clip = fixture_spoken(&vec![0.0; 24_000]);
        (app.world_mut().resource_mut::<ClipCache>()).insert("今天天氣很好。".to_owned(), clip);

        press_key(&mut app, character(' '));
        settle(&mut app);
        assert!(app.world().resource::<Playing>().is_sounding());
        assert!(!is_asking(&app), "it asked while there was audio");
        assert!(app.world().resource::<Jobs>().rows().is_empty());

        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);
        settle(&mut app);
        assert_eq!(chapter(&app), 1);
        assert_eq!(transport(&app).reading_from(), None);
        assert!(is_asking(&app), "it stopped without a word");
    }

    /// A voice that is there and would not load has nothing to download, so
    /// the reading says why instead.
    #[test]
    fn a_reading_with_a_voice_that_would_not_load_says_why() {
        let mut app = headless_app();
        speech_double(&app).failed("out of memory");
        read_text(&mut app, TWO_SENTENCES);
        let told = |app: &App| {
            let journal = app.world().resource::<Toasts>().journal();
            let why = journal
                .iter()
                .filter(|said| said.text.contains("out of memory"));
            why.count()
        };
        assert_eq!(told(&app), 1, "it is told as the voice fails");

        press_key(&mut app, character(' '));
        settle(&mut app);

        assert!(!is_asking(&app));
        assert_eq!(told(&app), 2, "it was not told again");
        assert_eq!(transport(&app).reading_from(), None);
    }

    /// A sentence played at a speed lasts its length over the speed, which
    /// is what its words are placed against; one already playing keeps the
    /// speed it started at.
    #[test]
    fn a_sentence_lasts_its_length_over_the_speed_it_started_at() {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        let speed = |factor| Speed::of(factor).expect("a step");
        set_speed(&mut app, speed(1.5));
        press_key(&mut app, character(' '));
        answer_speech(&mut app);
        let clip = app
            .world_mut()
            .resource_mut::<ClipCache>()
            .get("今天天氣很好。")
            .expect("the clip");
        let lasting = app.world().resource::<Playing>().duration();
        assert_eq!(lasting, clip.duration().div_f32(1.5));

        set_speed(&mut app, speed(0.5));
        settle(&mut app);
        assert_eq!(app.world().resource::<Playing>().duration(), lasting);
    }

    /// A clip whose voice said where it was has its words marked by that,
    /// as much sooner as it is played faster: 今天 is left at 700ms of the
    /// clip, where the estimate would leave it at 300.
    #[test]
    fn a_clip_that_says_where_the_voice_was_marks_its_words_by_that() {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        set_speed(&mut app, Speed::of(1.5).expect("a step"));
        let marks = [(6, 700), (21, 1_000)].map(|(byte, millis)| Mark { byte, millis });
        let clip = Spoken::timed(&vec![0.0; 24_000], 24_000, marks.to_vec()).expect("a clip");
        app.world_mut()
            .resource_mut::<ClipCache>()
            .insert("今天天氣很好。".to_owned(), clip);
        press_key(&mut app, character(' '));
        settle(&mut app);
        let mut word_at = |millis| {
            let player = app.world().resource::<Player>();
            player.pretend_position(Duration::from_millis(millis));
            settle(&mut app);
            app.world().resource::<Marked>().word().cloned()
        };

        assert_eq!(word_at(400), Some(0..6));
        assert_ne!(word_at(500), Some(0..6));
    }

    fn set_speed(app: &mut bevy_app::App, speed: Speed) {
        let mut preferences = app.world_mut().resource_mut::<Preferences>();
        preferences
            .change(&Setting::Speed(speed))
            .expect("no file to write");
    }

    #[test]
    fn the_last_sentence_ends_the_reading() {
        let mut app = voiced(headless_app());
        read_text(&mut app, "你好世界。");
        press_key(&mut app, character(' '));
        answer_speech(&mut app);

        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);

        assert!(!transport(&app).is_reading(), "it read past the text");
        assert!(app.world().resource::<Playing>().span().is_none());
    }

    /// A batch answers row by row as each utterance ends, which is by
    /// length rather than by reading order — so the count going up by one
    /// says a sentence is ready, not which. Reading waits for the sentence
    /// asked for, and for that one alone: not for the batch to drain, and
    /// not for whichever happened to finish first.
    #[test]
    fn reading_waits_for_the_sentence_asked_for_and_no_other() {
        let mut app = voiced(headless_app());
        queue_text(&mut app, "今天天氣很好。你好世界。他也好。");
        let batch = speech_double(&app)
            .asked_for()
            .expect("a batch was asked for");
        assert!(batch.len() > 1, "not a batch: {batch:?}");

        // The second sentence comes back first, as a shorter one would.
        speech_double(&app).spoke("你好世界。", 1.0);
        press_key(&mut app, character(' '));
        settle(&mut app);

        assert_eq!(
            transport(&app).reading_from(),
            Some(0),
            "space reads from the focus"
        );
        assert!(
            app.world().resource::<Playing>().span().is_none(),
            "a sentence other than the one asked for started the reading"
        );

        speech_double(&app).spoke("今天天氣很好。", 1.0);
        settle(&mut app);

        assert!(
            app.world().resource::<Playing>().span().is_some(),
            "the sentence asked for arrived and still did not play"
        );
    }

    /// The point of keeping a clip: going back over a sentence costs no
    /// synthesis, and — generation being sampled and unseeded — hears the
    /// reading it heard before rather than a fresh one.
    #[test]
    fn a_sentence_heard_again_is_not_spoken_again() {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        press_key(&mut app, character(' '));
        answer_speech(&mut app);
        let first = app
            .world_mut()
            .resource_mut::<ClipCache>()
            .get("今天天氣很好。");

        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        answer_speech(&mut app);
        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        settle(&mut app);

        assert!(
            speech_double(&app).asked().is_none(),
            "going back asked the voice again"
        );
        let again = app
            .world_mut()
            .resource_mut::<ClipCache>()
            .get("今天天氣很好。");
        assert_eq!(
            first.map(|clip| clip.samples),
            again.map(|clip| clip.samples),
            "the second hearing is a different reading"
        );
    }

    /// The key is the sentence, not where it sits, so editing a text keeps
    /// the clips of whatever survived the edit.
    #[test]
    fn a_sentence_that_survives_an_edit_keeps_its_clip() {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        press_key(&mut app, character(' '));
        answer_speech(&mut app);

        read_text(&mut app, "另一句。今天天氣很好。");
        press_key(&mut app, character(' '));
        settle(&mut app);

        assert!(
            app.world().resource::<ClipCache>().holds("今天天氣很好。"),
            "the clip went out with the text it was found in"
        );
    }
}
