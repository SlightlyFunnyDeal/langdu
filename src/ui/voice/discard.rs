//! Throwing away a reading, so that the next hearing is a fresh one.
//!
//! Generation is sampled, so a sentence occasionally comes back silent or
//! garbled, and a cache that keeps the first reading forever keeps that one
//! too. The reader's ear is the only judge of a clip — silence and a quiet
//! sentence are the same samples, and the checkpoint gives no confidence
//! away — so what the cache needs is not detection but a way to be told.

use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::{In, SystemParam};

use crate::ui::book::export::Exporting;
use crate::ui::book::opened::Opened;

use crate::common::command::{Args, Outcome};
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::state::Reading;
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::transport::Voice;
use rust_i18n::t;

/// Throws away the clip of the sentence in hand, so that the next hearing
/// is a fresh reading.
pub fn respeak_sentence(
    _: In<Args>,
    reading: Res<Reading>,
    focused: Focused,
    mut discarding: Discarding,
    mut voice: Voice,
) -> Outcome {
    // An export has named its clips by path and opens them as it goes.
    if discarding.exporting.is_some() {
        return Outcome::refused(t!("respeak.exporting"));
    }
    let Some(target) = voice.sentence_in_hand(&focused) else {
        return Outcome::refused(t!("respeak.no-sentence"));
    };
    let Some(span) = reading.sentence_span(target) else {
        return Outcome::refused(t!("respeak.no-sentence"));
    };

    discarding.forget(reading.word(&span));
    empty_the_sink(&mut voice);
    Outcome::Done
}

/// The cache a reading is thrown out of, and the queue that has to speak
/// it again.
#[derive(SystemParam)]
pub struct Discarding<'w> {
    cache: ResMut<'w, ClipCache>,
    jobs: ResMut<'w, Jobs>,
    opened: Res<'w, Opened>,
    /// An export under way, which a reading is not thrown away under.
    exporting: Option<Res<'w, Exporting>>,
}

impl Discarding<'_> {
    /// Throws one sentence away, and puts the open chapter's job back to
    /// work if it had nothing left to do.
    fn forget(&mut self, sentence: &str) {
        self.cache.forget(sentence);
        self.jobs
            .revive_finished(Some(self.opened.index()), JobKind::Speak);
    }
}

/// Lets go of the clip being read, which is one of those just thrown away.
///
/// The reading stays where it stands: feeding it again is the business of
/// the system that feeds it anyway, once the queue has put another clip
/// there.
pub fn empty_the_sink(voice: &mut Voice) {
    if voice.reading_from().is_some() {
        voice.restart();
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use bevy_input::keyboard::Key;

    use crate::ui::book::export::Exporting;
    use crate::ui::queue::tasks::Tasks;
    use crate::ui::test_harness::{
        answer_speech, focused, headless_app, queue_text, said, settle, speech_double, voiced,
    };
    use crate::ui::voice::cache::ClipCache;
    use crate::ui::voice::playback::Playing;
    use crate::ui::voice::transport::Transport;
    use plurimus::testing::{character, press_key};
    use rust_i18n::t;

    const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";
    const FIRST: &str = "今天天氣很好。";

    fn respeak(app: &mut App) {
        press_key(app, character('R'));
    }

    /// A text read all the way into the cache, with nothing outstanding.
    fn prepared(text: &str) -> App {
        let mut app = voiced(headless_app());
        queue_text(&mut app, text);
        for _ in 0..4 {
            answer_speech(&mut app);
        }
        app
    }

    /// The whole point: a sentence that sounded wrong stops being the
    /// answer, and the voice is asked for it again.
    #[test]
    fn respeaking_the_sentence_being_read_asks_for_it_again() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);

        respeak(&mut app);

        assert!(
            !app.world().resource::<ClipCache>().holds(FIRST),
            "the clip that sounded wrong was kept"
        );
        let asked = speech_double(&app)
            .asked_for()
            .expect("it was not asked again");
        assert!(asked.contains(&FIRST.to_owned()), "{asked:?}");
    }

    /// An export reads the clips it named as it goes, so a reading it may
    /// have named is not thrown away from under it.
    #[test]
    fn respeaking_is_refused_while_an_export_runs() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        let world = app.world_mut();
        let (exporting, _says, _stop) =
            Exporting::standing("somewhere.epub", &mut world.resource_mut::<Tasks>());
        world.insert_resource(exporting);

        respeak(&mut app);

        assert_eq!(said(&app), Some(&*t!("respeak.exporting")));
        assert!(
            app.world().resource::<ClipCache>().holds(FIRST),
            "a clip the export may have named was thrown away"
        );
    }

    /// Rejecting what is sounding must stop it there, rather than leaving
    /// the reader to sit out the rest of a reading they have refused.
    #[test]
    fn the_bad_clip_stops_and_the_new_one_takes_its_place() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        assert!(app.world().resource::<Playing>().span().is_some());

        respeak(&mut app);
        assert!(
            app.world().resource::<Playing>().span().is_none(),
            "the rejected clip went on sounding"
        );

        answer_speech(&mut app);
        settle(&mut app);

        assert!(
            app.world().resource::<Playing>().span().is_some(),
            "the fresh reading never played"
        );
        assert_eq!(
            app.world().resource::<Transport>().reading_from(),
            Some(0),
            "rejecting a sentence moved the reading off it"
        );
    }

    /// A reader who has looked ahead is still hearing the sentence the
    /// voice is on, so that — not what their eye rests on — is what a
    /// rejection means.
    #[test]
    fn a_rejection_takes_what_is_heard_rather_than_what_is_looked_at() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        for _ in 0..4 {
            press_key(&mut app, Key::ArrowRight);
        }
        assert_eq!(
            focused(&app),
            Some("你好"),
            "the focus never left the first"
        );

        respeak(&mut app);

        let cache = app.world().resource::<ClipCache>();
        assert!(!cache.holds(FIRST), "the sentence being heard was kept");
        assert!(
            cache.holds("你好世界。"),
            "the sentence being looked at was rejected instead"
        );
    }

    /// The likeliest moment to reject a clip is just after stopping it, so
    /// a held reading is still a reading: what the voice stands on is what
    /// a rejection means, however far the eye has wandered since.
    #[test]
    fn a_rejection_while_held_takes_the_sentence_the_voice_stopped_on() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        press_key(&mut app, character(' '));
        for _ in 0..4 {
            press_key(&mut app, Key::ArrowRight);
        }
        assert_eq!(focused(&app), Some("你好"), "the focus never moved");

        respeak(&mut app);

        let cache = app.world().resource::<ClipCache>();
        assert!(!cache.holds(FIRST), "the sentence it stopped on was kept");
        assert!(
            cache.holds("你好世界。"),
            "the focused sentence was rejected instead"
        );
    }

    /// With no reading under way there is no voice to speak of, so the
    /// focus is what a rejection means.
    #[test]
    fn respeaking_while_nothing_sounds_takes_the_focused_sentence() {
        let mut app = prepared(TWO_SENTENCES);

        respeak(&mut app);

        let cache = app.world().resource::<ClipCache>();
        assert!(!cache.holds(FIRST), "the focused sentence was kept");
        assert!(cache.holds("你好世界。"), "another sentence went with it");
    }

    /// A held reading is a reader's own pause; rejecting a clip is not a
    /// reason to take it off hold.
    #[test]
    fn a_held_reading_stays_held_through_a_rejection() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        press_key(&mut app, character(' '));

        respeak(&mut app);

        let transport = app.world().resource::<Transport>();
        assert!(transport.is_paused(), "it came off hold");
        assert_eq!(transport.reading_from(), Some(0));
    }

    /// With no text there is nothing to speak again: the reader is told
    /// there is no text yet, and nothing is asked of the voice.
    #[test]
    fn respeaking_with_no_text_is_refused() {
        let mut app = voiced(headless_app());

        respeak(&mut app);

        assert_eq!(said(&app), Some("尚無文字"));
        assert!(speech_double(&app).asked().is_none());
    }
}
