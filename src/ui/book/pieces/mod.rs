//! Fetching what a session lacks from inside the reader: a voice, the
//! translator, the recordings, or a dictionary, each a task in the jobs.
//!
//! One thread downloads at a time and what else is asked for waits its
//! turn, so that no two ever write one file: a fetch cancelled is waited
//! for until its thread has ended, not only until its task has. What has
//! arrived is put to use here: a voice starts reading, the translator is
//! made known to the thread that asks it, a dictionary goes on the list.

mod reach;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource, World};
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use crate::client::fetch::Fetchable;
pub use crate::client::fetch::Said;
use crate::client::shelf::Staged;
use crate::client::voice::{VoiceKind, VoiceState};
use crate::common::command::{Args, Outcome};
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::{TaskId, TaskKind, TaskStatus, Tasks};
use crate::ui::reading::translation::want_english;
use crate::ui::reading::welcome::Equipment;
use crate::ui::settings::Preferences;
use crate::ui::text::byte_size;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::voicing::{SwitchVoice, Voicing};

#[cfg(test)]
pub use reach::PieceDouble;
pub use reach::PieceReach;

/// Asks for a piece, which is fetched once the reader has agreed to its
/// size, or at once where it is a dictionary or nothing of it is missing.
#[derive(Message, Debug, Clone)]
pub struct WantPiece {
    /// What is asked for.
    pub what: Fetchable,
    /// Who is to read once it arrives, where it was asked for by picking
    /// them.
    pub wish: Option<SwitchVoice>,
}

impl WantPiece {
    /// `what`, for its own sake.
    #[must_use]
    pub const fn of(what: Fetchable) -> Self {
        Self { what, wish: None }
    }
}

/// How far a piece asked for has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underway {
    /// Another is fetched before it.
    Waiting,
    /// This much of it is there, as a whole percent.
    Arriving(u8),
}

impl Underway {
    /// What is said of it.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Waiting => t!("pieces.waiting").into_owned(),
            Self::Arriving(percent) => format!("{percent}%"),
        }
    }
}

/// A piece agreed to, and the task it is listed under.
struct Wanted {
    what: Fetchable,
    task: TaskId,
    stop: Arc<AtomicBool>,
}

/// The piece a thread is fetching.
struct Arriving {
    wanted: Wanted,
    percent: u8,
    /// Whether it was cancelled, and its thread has yet to end.
    is_let_go: bool,
    // Behind a lock because a receiver is not `Sync`, and a resource is.
    heard: Mutex<Receiver<Said>>,
}

impl Arriving {
    /// The last percent said since the last look, and how it ended, once it
    /// has.
    fn heard(&self) -> (Option<u8>, Option<Result<Option<Staged>, String>>) {
        let interrupted = || Some(Err(t!("pieces.interrupted").into_owned()));
        let Ok(heard) = self.heard.lock() else {
            return (None, interrupted());
        };
        let mut percent = None;
        loop {
            match heard.try_recv() {
                Ok(Said::Arriving(of)) => percent = Some(of),
                Ok(Said::Ended(ended)) => return (percent, Some(ended)),
                Err(TryRecvError::Empty) => return (percent, None),
                Err(TryRecvError::Disconnected) => return (percent, interrupted()),
            }
        }
    }
}

/// What is being fetched, what waits its turn, and who is to read once
/// their voice is there.
#[derive(Resource)]
pub struct Pieces {
    reach: PieceReach,
    running: Option<Arriving>,
    waiting: VecDeque<Wanted>,
    wish: Option<SwitchVoice>,
}

impl Pieces {
    /// Nothing asked for yet, and everything fetched through `reach`.
    #[must_use]
    pub const fn new(reach: PieceReach) -> Self {
        Self {
            reach,
            running: None,
            waiting: VecDeque::new(),
            wish: None,
        }
    }

    /// How far `what` has got, where it has been asked for.
    #[must_use]
    pub fn underway(&self, what: Fetchable) -> Option<Underway> {
        let arriving = self
            .running
            .iter()
            .filter(|running| !running.is_let_go)
            .map(|running| (&running.wanted, Underway::Arriving(running.percent)));
        let waiting = self
            .waiting
            .iter()
            .map(|wanted| (wanted, Underway::Waiting));
        arriving
            .chain(waiting)
            .find(|(wanted, _)| wanted.what.covers(what))
            .map(|(_, underway)| underway)
    }

    /// How much of `what` a fetch would still download.
    #[must_use]
    pub fn bytes_missing(&self, what: Fetchable) -> u64 {
        what.bytes_missing(&self.reach.root)
    }

    /// Lets go of who was to read once their voice arrived, someone else
    /// having been picked.
    pub fn forget_wish(&mut self) {
        self.wish = None;
    }

    /// Puts `want` behind what is being fetched, listed in `tasks`.
    fn begin(&mut self, want: WantPiece, tasks: &mut Tasks) {
        let what = want.what;
        let (task, stop) = tasks.start_stoppable(TaskKind::Piece { what });
        tasks.note(task, Underway::Waiting.label());
        self.waiting.push_back(Wanted { what, task, stop });
        if want.wish.is_some() {
            self.wish = want.wish;
        }
    }

    /// What its fetches are started by, which a test answers through.
    #[cfg(test)]
    pub const fn reach(&self) -> &PieceReach {
        &self.reach
    }
}

/// What a piece is called.
#[must_use]
pub fn called(what: Fetchable) -> String {
    let voice = VoiceKind::ALL
        .into_iter()
        .find(|voice| voice.fetchable() == what);
    if let Some(named) = voice
        .map(VoiceKind::model_name)
        .or_else(|| what.dictionary_name())
    {
        return named.to_owned();
    }
    match what {
        Fetchable::Recordings => t!("pieces.recordings"),
        Fetchable::Fonts => t!("pieces.fonts"),
        Fetchable::Models => t!("pieces.models"),
        Fetchable::Translator1_7b => t!("pieces.translator-1-7b"),
        _ => t!("pieces.translator"),
    }
    .into_owned()
}

/// Everything a piece reaches: the box that asks for it, the jobs it is
/// listed in, and what it is put to use by once it is there.
#[derive(SystemParam)]
pub struct Supplying<'w, 's> {
    pieces: ResMut<'w, Pieces>,
    tasks: ResMut<'w, Tasks>,
    toasts: ResMut<'w, Toasts>,
    confirm: ResMut<'w, Confirm>,
    preferences: ResMut<'w, Preferences>,
    voicing: Res<'w, Voicing>,
    speech: ResMut<'w, Speech>,
    equipment: ResMut<'w, Equipment>,
    switches: MessageWriter<'w, SwitchVoice>,
    commands: Commands<'w, 's>,
}

/// Asks for the piece named, or for the voice in use.
pub fn fetch_piece(
    In(args): In<Args>,
    voicing: Res<Voicing>,
    mut wants: MessageWriter<WantPiece>,
) -> Outcome {
    let what = match args.positional(0) {
        Some(written) => {
            Fetchable::named(written).ok_or_else(|| t!("pieces.no-such", written = written))
        }
        None => voicing.fetches(voicing.voice()).ok_or_else(|| {
            let path = voicing.models_of(voicing.voice());
            t!("pieces.elsewhere", path = path.display())
        }),
    };
    match what {
        Ok(what) => {
            wants.write(WantPiece::of(what));
            Outcome::Done
        }
        Err(why) => Outcome::refused(why),
    }
}

/// Answers each piece asked for since the last frame.
pub fn answer_wants(mut wants: MessageReader<WantPiece>, mut supplying: Supplying) {
    for want in wants.read() {
        supplying.answer(want.clone());
    }
}

/// Notes how far the piece being fetched has got, puts it to use once it is
/// there, and starts the next one waiting.
pub fn settle_pieces(mut supplying: Supplying) {
    if supplying.pieces.running.is_none() && supplying.pieces.waiting.is_empty() {
        return;
    }
    supplying.let_go();
    if let Some((wanted, ended)) = supplying.hear() {
        supplying.finish(&wanted, ended);
    }
    supplying.start_next();
    supplying.keep_wish();
}

impl Supplying<'_, '_> {
    /// Refuses what is on its way or here already, starts a dictionary or
    /// what needs no download, and asks before anything else.
    fn answer(&mut self, want: WantPiece) {
        let (what, name) = (want.what, called(want.what));
        if self.pieces.underway(what).is_some() {
            if want.wish.is_some() {
                self.pieces.wish = want.wish;
            }
            self.toasts.warn(t!("pieces.already", name = name));
            return;
        }
        if what.dictionary_name().is_some() {
            if what.is_listed_in(&self.preferences.settings().dictionaries) {
                self.toasts.warn(t!("dict.exists", name = name));
            } else {
                self.pieces.begin(want, &mut self.tasks);
            }
            return;
        }
        let missing = self.pieces.bytes_missing(what);
        if missing > 0 {
            self.ask(want, &name, missing);
        } else if want.wish.is_some() || self.starts_voice(what) || self.starts_translator(what) {
            self.pieces.begin(want, &mut self.tasks);
        } else {
            self.toasts.say(t!("pieces.here", name = name));
        }
    }

    /// Asks whether to download `missing` bytes for `want`.
    fn ask(&mut self, want: WantPiece, name: &str, missing: u64) {
        let size = byte_size(missing);
        self.confirm.ask(
            t!("pieces.ask.title", name = name),
            t!("pieces.ask.message", about = want.what.about(), size = size),
            t!("pieces.ask.primary"),
            move |world: &mut World| {
                world.resource_scope(|world, mut tasks| {
                    world.resource_mut::<Pieces>().begin(want, &mut tasks);
                });
            },
        );
    }

    /// Lets go of what was cancelled: one waiting is off the list, and one
    /// being fetched is no longer said to be, though its thread is waited
    /// for.
    fn let_go(&mut self) {
        let is_cancelled = |wanted: &Wanted| !self.tasks.is_running(wanted.task);
        if self.pieces.waiting.iter().any(is_cancelled) {
            self.pieces.waiting.retain(|wanted| !is_cancelled(wanted));
        }
        let is_newly_so = |running: &Arriving| !running.is_let_go && is_cancelled(&running.wanted);
        if self.pieces.running.as_ref().is_some_and(is_newly_so)
            && let Some(running) = &mut self.pieces.running
        {
            running.is_let_go = true;
        }
    }

    /// Notes the percent last said of the piece being fetched, and answers
    /// with it once its thread has ended, and how.
    ///
    /// The pieces are marked changed only where there was news, since the
    /// page and the lists are drawn again from them.
    fn hear(&mut self) -> Option<(Wanted, Result<Option<Staged>, String>)> {
        let running = self.pieces.bypass_change_detection().running.as_mut()?;
        let (percent, ended) = running.heard();
        let percent = percent.filter(|percent| *percent != running.percent);
        if let Some(percent) = percent.filter(|_| !running.is_let_go) {
            running.percent = percent;
            let task = running.wanted.task;
            self.tasks.note(task, Underway::Arriving(percent).label());
            self.pieces.set_changed();
        }
        let ended = ended?;
        self.pieces
            .running
            .take()
            .map(|running| (running.wanted, ended))
    }

    /// Puts what arrived to use and says so, or says why it did not; a
    /// cancelled one says nothing, whatever its thread came to.
    fn finish(&mut self, wanted: &Wanted, ended: Result<Option<Staged>, String>) {
        if !self.tasks.is_running(wanted.task) {
            return;
        }
        let name = called(wanted.what);
        let status = match ended.and_then(|staged| self.put_to_use(wanted.what, staged)) {
            Ok(said) => {
                self.toasts.say(said);
                TaskStatus::Done
            }
            Err(why) => {
                self.toasts
                    .warn(t!("pieces.failed", name = name, reason = why));
                TaskStatus::Failed
            }
        };
        self.tasks.end(wanted.task, status);
    }

    /// Lists `staged`, reads with the voice `what` is, or translates with
    /// the translator it is, and answers with what is said of it.
    fn put_to_use(&mut self, what: Fetchable, staged: Option<Staged>) -> Result<String, String> {
        if let Some(staged) = staged {
            let listed =
                Preferences::import_dictionary(&mut self.preferences, staged, Some(what.name()))?;
            return Ok(t!("pieces.listed", name = listed.name).into_owned());
        }
        if self.starts_translator(what) {
            self.equipment.translator.is_present = true;
            self.speech.translator_arrived();
            if self.speech.translator().is_usable() {
                self.commands.run_system_cached(want_english);
            }
        }
        let arrived = |wish: &mut SwitchVoice| what.covers(wish.voice.fetchable());
        if let Some(wish) = self.pieces.wish.take_if(arrived) {
            self.switches.write(wish);
        } else if self.starts_voice(what) {
            self.switches.write(SwitchVoice {
                voice: self.voicing.voice(),
                speaker: self.voicing.speaker().to_owned(),
            });
        }
        Ok(t!("pieces.arrived", name = called(what)).into_owned())
    }

    /// Whether `what` is the voice in use, which would not read without it.
    fn starts_voice(&self, what: Fetchable) -> bool {
        matches!(self.speech.state(), VoiceState::Failed(_))
            && self
                .voicing
                .fetches(self.voicing.voice())
                .is_some_and(|voice| what.covers(voice))
    }

    /// Whether `what` is the translator the session looked for and did not
    /// find.
    fn starts_translator(&self, what: Fetchable) -> bool {
        !self.equipment.translator.is_present
            && self
                .equipment
                .translator
                .fetch
                .is_some_and(|translator| what.covers(translator))
    }

    /// Starts fetching the next piece waiting, once the thread before it
    /// has ended.
    fn start_next(&mut self) {
        if self.pieces.running.is_some() || self.pieces.waiting.is_empty() {
            return;
        }
        let Some(wanted) = self.pieces.waiting.pop_front() else {
            return;
        };
        let dir = self.preferences.dictionaries_dir();
        let started = self
            .pieces
            .reach
            .start(wanted.what, Arc::clone(&wanted.stop), dir);
        let Ok(heard) = started else {
            self.tasks.end(wanted.task, TaskStatus::Failed);
            self.toasts.warn(t!("pieces.no-thread"));
            return;
        };
        self.tasks.note(wanted.task, Underway::Arriving(0).label());
        self.pieces.running = Some(Arriving {
            wanted,
            percent: 0,
            is_let_go: false,
            heard: Mutex::new(heard),
        });
    }

    /// Keeps who is to read only while their voice is on its way.
    fn keep_wish(&mut self) {
        let pieces = &self.pieces;
        let is_coming = |wish: &SwitchVoice| pieces.underway(wish.voice.fetchable()).is_some();
        if pieces.wish.as_ref().is_some_and(|wish| !is_coming(wish)) {
            self.pieces.wish = None;
        }
    }
}
