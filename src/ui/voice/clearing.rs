//! How much a clear takes, and the offer to take more.
//!
//! What a sentence has been given is a clip and an English rendering, and
//! a clear takes both: they are kept in one directory under one key, and a
//! reader clearing a text means the text rather than one of its answers.
//!
//! Clearing everything there is is never what a first press does, and
//! never what any press does unasked: a second press while the first's
//! offer stands, or the scope named outright, puts the question, and only
//! the answer clears.

use std::time::Duration;

use bevy_ecs::prelude::{Res, ResMut, Resource, World};
use bevy_ecs::system::{In, SystemParam};

use crate::common::command::argument::Cleared;
use crate::common::command::{Args, Outcome, spellings};
use crate::ui::book::export::Exporting;
use crate::ui::book::import::Importing;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::toast::{Toasts, Told};
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::queue::tasks::Tasks;
use crate::ui::reading::state::Reading;
use crate::ui::voice::cache::Caches;
use crate::ui::voice::discard::empty_the_sink;
use crate::ui::voice::transport::Voice;
use rust_i18n::t;

/// How long a second `X` escalates for. Long enough to read the
/// offer and decide, short enough that a window left open behind a reader
/// does not surprise the next press.
const ESCALATION_WINDOW: Duration = Duration::from_secs(3);

/// The line a clear's key writes, which its offer runs again.
const CLEAR: &str = "cache-clear";

/// What the last clear took, and when.
///
/// Clearing the whole cache is never what a first press does, and the
/// first press's toast says so for as long as a second press would still
/// mean it.
#[derive(Debug, Default, Resource)]
pub struct Clearing(Option<(Cleared, Told)>);

impl Clearing {
    /// What the last press cleared, while the offer it made is still on
    /// screen.
    ///
    /// The offer and the window it opens are one thing: a second press
    /// takes more only while the words saying so can still be read, so
    /// what is drawn is what decides rather than a second clock started
    /// beside it.
    pub fn cleared(&self, toasts: &Toasts) -> Option<Cleared> {
        self.0
            .filter(|(_, told)| toasts.is_standing(*told))
            .map(|(cleared, _)| cleared)
    }
}

/// What a clear records and what it says, which stand for the same while:
/// an offer still on screen after the press that would take it up has
/// stopped meaning that is an offer that lies.
#[derive(SystemParam)]
pub struct Offer<'w> {
    clearing: ResMut<'w, Clearing>,
    confirm: ResMut<'w, Confirm>,
    toasts: ResMut<'w, Toasts>,
    jobs: ResMut<'w, Jobs>,
    opened: Res<'w, Opened>,
    keys: Res<'w, Keys>,
    /// An export under way, which a clear of either scope waits for.
    exporting: Option<Res<'w, Exporting>>,
}

impl Offer<'_> {
    /// What the last press cleared, while its offer still stands.
    fn cleared(&self) -> Option<Cleared> {
        self.clearing.cleared(&self.toasts)
    }

    /// Records what was taken, and says so for as long as a second press
    /// would still take more.
    fn took(&mut self, cleared: Cleared) {
        // What was thrown away leaves its chapter short again, and a clear
        // takes both kinds, so a job of either that stopped has something.
        let chapter = match cleared {
            Cleared::Text => Some(self.opened.index()),
            Cleared::Everything => None,
        };
        for kind in JobKind::ALL {
            self.jobs.revive_finished(chapter, kind);
        }
        let told = match cleared {
            Cleared::Text => {
                let told = (self.toasts).say_for(t!("cache.text-cleared"), ESCALATION_WINDOW);
                // The second press offered, under whatever key the reader
                // bound the clear to.
                let clear = self.keys.0.binding_for(CLEAR);
                if let Some(&clear) = clear {
                    (self.toasts).offer(told, clear, t!("cache.clear-everything"));
                }
                told
            }
            Cleared::Everything => self
                .toasts
                .say_for(t!("cache.all-cleared"), ESCALATION_WINDOW),
        };
        self.clearing.0 = Some((cleared, told));
    }
}

/// Throws away what this text has been given, or asks before throwing
/// away everything there is if that is what was named, or what the press
/// before this one left it offering.
pub fn clear_cache(
    In(args): In<Args>,
    reading: Res<Reading>,
    mut caches: Caches,
    mut offer: Offer,
    mut voice: Voice,
) -> Outcome {
    let cleared = match args.positional(0) {
        Some(written) => {
            let Some(named) = Cleared::named(written) else {
                let offered = spellings(&Cleared::SPELLINGS);
                return Outcome::refused(t!(
                    "cache.no-such-scope",
                    written = written,
                    offered = offered
                ));
            };
            named
        }
        None if offer.cleared() == Some(Cleared::Text) => Cleared::Everything,
        None => Cleared::Text,
    };
    // An export has named its files by path and opens them as it goes, so
    // a clear of either scope would take them from under it.
    if offer.exporting.is_some() {
        return Outcome::refused(t!("cache.exporting"));
    }
    if cleared == Cleared::Everything {
        offer.confirm.ask_destructive(
            t!("confirm.clear.title"),
            t!("confirm.clear.message"),
            t!("confirm.clear.primary"),
            |world: &mut World| {
                if let Err(error) = world.run_system_cached(clear_everything) {
                    tracing::error!(%error, "clearing every cache did not run");
                }
            },
        );
        return Outcome::Done;
    }
    for sentence in reading.sentences() {
        caches.forget(sentence);
    }
    offer.took(Cleared::Text);
    empty_the_sink(&mut voice);
    Outcome::Done
}

/// Throws away everything either cache holds, once that has been
/// confirmed.
fn clear_everything(
    mut caches: Caches,
    mut offer: Offer,
    mut voice: Voice,
    importing: Option<Res<Importing>>,
    mut tasks: ResMut<Tasks>,
) {
    // The question may have been standing when an export began.
    if offer.exporting.is_some() {
        offer.toasts.warn(t!("cache.exporting"));
        return;
    }
    // A name the import sent before the sweep and the frame took after it
    // would be claimed with no file behind it; cancelled, it is never taken.
    if let Some(importing) = importing {
        tasks.cancel(importing.task());
    }
    caches.forget_all();
    offer.took(Cleared::Everything);
    empty_the_sink(&mut voice);
}

#[cfg(test)]
mod tests {
    use bevy_app::App;

    use super::Clearing;
    use crate::ui::chrome::toast::Toasts;
    use crate::ui::test_harness::{
        answer_speech, confirm, fixture_spoken, headless_app, queue_text, run_command, said,
        settle, voiced,
    };
    use crate::ui::voice::cache::ClipCache;
    use crate::ui::voice::playback::Playing;
    use crate::ui::voice::transport::Transport;
    use plurimus::input::KeyModifiers;
    use plurimus::testing::{character, composed_frame, press_key};
    use plurimus::testing::{click, press_key_with};

    const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";
    const FIRST: &str = "今天天氣很好。";

    /// A sentence of another text, so that a clear told to take this
    /// text's has something it must leave alone.
    const ELSEWHERE: &str = "別的文章。";

    /// A text with both its sentences spoken for, which is what a clear
    /// has to take away.
    fn prepared(text: &str) -> App {
        let mut app = voiced(headless_app());
        queue_text(&mut app, text);
        answer_speech(&mut app);
        answer_speech(&mut app);
        settle(&mut app);
        app
    }

    /// What the last press took, while its offer still stands.
    fn cleared(app: &App) -> Option<super::Cleared> {
        app.world()
            .resource::<Clearing>()
            .cleared(app.world().resource::<Toasts>())
    }

    fn clear(app: &mut App) {
        press_key(app, character('X'));
    }

    /// The same app, with a clip kept for a sentence outside the text.
    fn holding_elsewhere(text: &str) -> App {
        let mut app = prepared(text);
        app.world_mut()
            .resource_mut::<ClipCache>()
            .insert(ELSEWHERE.to_owned(), fixture_spoken(&[0.25]));
        app
    }

    /// The first press is this text and no more, which is what makes the
    /// second press the only destructive one.
    #[test]
    fn clearing_takes_this_text_and_leaves_the_rest() {
        let mut app = holding_elsewhere(TWO_SENTENCES);

        clear(&mut app);

        let cache = app.world().resource::<ClipCache>();
        assert!(!cache.holds(FIRST), "the text's own clip was kept");
        assert!(!cache.holds("你好世界。"), "only part of the text went");
        assert!(cache.holds(ELSEWHERE), "a first press cleared everything");
    }

    /// `Ctrl+X` is the platform's Cut, so it clears nothing.
    #[test]
    fn the_chord_it_used_to_be_clears_nothing() {
        let mut app = holding_elsewhere(TWO_SENTENCES);

        press_key_with(
            &mut app,
            character('x'),
            KeyModifiers::none().with_ctrl(true),
        );

        assert!(app.world().resource::<ClipCache>().holds(FIRST));
    }

    /// The second press asks, and only the answer takes everything.
    #[test]
    fn pressing_again_inside_the_window_clears_everything_once_confirmed() {
        let mut app = holding_elsewhere(TWO_SENTENCES);

        clear(&mut app);
        clear(&mut app);
        assert!(
            app.world().resource::<ClipCache>().holds(ELSEWHERE),
            "the second press cleared without asking"
        );
        confirm(&mut app);

        assert!(
            !app.world().resource::<ClipCache>().holds(ELSEWHERE),
            "the escalation left another text's clip behind"
        );
    }

    /// The offer is what makes the second press a confirmation rather than
    /// a coincidence: once it has left the screen, a press means what a
    /// first press means again.
    #[test]
    fn an_offer_off_the_screen_makes_the_next_press_a_first_press() {
        let mut app = holding_elsewhere(TWO_SENTENCES);
        clear(&mut app);
        app.world_mut().resource_mut::<Toasts>().pretend_lapsed();

        clear(&mut app);

        assert!(
            app.world().resource::<ClipCache>().holds(ELSEWHERE),
            "a press seconds apart from the last cleared everything"
        );
    }

    #[test]
    fn what_was_cleared_is_said_with_what_a_second_press_takes() {
        let mut app = prepared(TWO_SENTENCES);

        clear(&mut app);
        settle(&mut app);
        let offered = composed_frame(&app);

        clear(&mut app);
        settle(&mut app);
        let escalated = composed_frame(&app);

        assert!(offered.contains("X 全 部 清 除"), "{offered}");
        assert!(escalated.contains("全 部 清 除"), "{escalated}");
    }

    /// A click on the offer's key takes it up, as a second press does.
    #[test]
    fn a_click_on_the_offer_clears_everything_once_confirmed() {
        let mut app = holding_elsewhere(TWO_SENTENCES);
        clear(&mut app);
        settle(&mut app);
        settle(&mut app);
        let frame = composed_frame(&app);
        let (row, col) = (frame.lines().enumerate())
            .find_map(|(row, line)| {
                let at = line.find("X 全")?;
                Some((row, line[..at].chars().count()))
            })
            .expect("the offer's key is drawn");

        let at = |n: usize| u16::try_from(n).expect("on the screen");
        click(&mut app, at(col), at(row));
        confirm(&mut app);

        assert!(
            !app.world().resource::<ClipCache>().holds(ELSEWHERE),
            "a click on the offer left another text's clip behind"
        );
    }

    /// The offer expires on its own clock, so the screen has to stop
    /// making it without a key being pressed.
    #[test]
    fn the_offer_leaves_the_screen_when_it_lapses() {
        let mut app = prepared(TWO_SENTENCES);
        clear(&mut app);
        settle(&mut app);
        assert!(composed_frame(&app).contains("X 全 部 清 除"));

        app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
        settle(&mut app);

        assert!(
            !composed_frame(&app).contains("X 全 部 清 除"),
            "the screen went on offering an escalation no press would take"
        );
    }

    /// A clear takes the clip out from under the sentence being read, so
    /// the sink has to let go of it rather than play a clip nothing holds.
    #[test]
    fn clearing_stops_what_is_sounding() {
        let mut app = prepared(TWO_SENTENCES);
        press_key(&mut app, character(' '));
        settle(&mut app);
        assert!(app.world().resource::<Playing>().span().is_some());

        clear(&mut app);

        assert!(
            app.world().resource::<Playing>().span().is_none(),
            "a cleared clip went on sounding"
        );
        assert_eq!(
            app.world().resource::<Transport>().reading_from(),
            Some(0),
            "clearing moved the reading"
        );
    }

    /// Naming the scope outright spares the double press, but not the
    /// question: everything goes once it is answered.
    #[test]
    fn a_clear_told_to_take_everything_takes_it_once_confirmed() {
        let mut app = prepared(TWO_SENTENCES);
        assert!(app.world().resource::<ClipCache>().holds(FIRST));

        run_command(&mut app, "cache-clear all");
        assert!(
            app.world().resource::<ClipCache>().holds(FIRST),
            "naming the scope cleared without asking"
        );
        confirm(&mut app);

        assert!(!app.world().resource::<ClipCache>().holds(FIRST));
        assert_eq!(
            cleared(&app),
            Some(super::Cleared::Everything),
            "naming a scope did not take it"
        );
    }

    /// The offer only means anything while it can be read, and the stack
    /// is shallow: a queue saying what it has finished can push the offer
    /// off the screen while a second press would still take everything.
    #[test]
    fn an_offer_pushed_off_the_screen_stops_offering() {
        let mut app = holding_elsewhere(TWO_SENTENCES);
        clear(&mut app);
        assert_eq!(cleared(&app), Some(super::Cleared::Text));

        for at in 0..8 {
            app.world_mut()
                .resource_mut::<Toasts>()
                .say(format!("第{at}章 已完成"));
        }

        assert_eq!(
            cleared(&app),
            None,
            "an offer nobody can read still offered to take everything"
        );
    }

    #[test]
    fn a_clear_asked_for_a_scope_there_is_none_of_says_which_there_are() {
        let mut app = prepared(TWO_SENTENCES);

        run_command(&mut app, "cache-clear everything");

        assert_eq!(said(&app), Some("無此範圍：everything，只有 text、all"));
        assert!(
            app.world().resource::<ClipCache>().holds(FIRST),
            "a refused clear threw something away anyway"
        );
    }
}
