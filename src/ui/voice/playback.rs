//! Audio out, on its own thread.
//!
//! The device sink is not `Send`, so a thread owns it ([`sink`]) and the app
//! reaches it through a channel.
//!
//! What comes back is read rather than received: a position is only ever
//! interesting as it is now, and a channel of them would deliver a queue of
//! stale ones. Finishing a clip is the exception, since missing it would
//! stop a reading, so it is counted and turned into a message.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

pub use crate::client::cache::Clip;

use crate::client::device::outlived_here;
use crate::common::clip::Mark;
use crate::ui::voice::resting::{Rests, Shown};
use bevy_ecs::prelude::{Local, Message, MessageWriter, Res, ResMut, Resource};

mod sink;

/// How long a clip is silent before it sounds, and after.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Silence {
    /// Before.
    pub before: Duration,
    /// And after.
    pub after: Duration,
}

/// What the app asks of the thread.
enum Command {
    /// Play this at this speed with this silence around it, cutting off
    /// whatever is still sounding.
    Play(Clip, f32, Silence),
    /// The same, for a clip whose end carries no reading on: a sample.
    Preview(Clip, f32),
    /// Hold where it is.
    Pause,
    /// Carry on from there.
    Resume,
    /// Move to this far into the clip, held or not.
    Seek(Duration),
    /// Stop, and keep nothing.
    Stop,
}

/// What the thread leaves for the app to read.
#[derive(Debug, Default)]
struct Shared {
    /// How far into the clip the sink has reached, in milliseconds.
    position: AtomicU64,
    /// How many clips have played to their end.
    completed: AtomicUsize,
    /// How many previews were asked for, which is what a test reads.
    #[cfg(test)]
    previews: AtomicUsize,
    /// How many clips were handed over to play, which a test reads too.
    #[cfg(test)]
    plays: AtomicUsize,
    /// The silence that went with the last of them.
    #[cfg(test)]
    silence: std::sync::Mutex<Silence>,
}

/// A clip reached its end, which is what carries a reading onward.
#[derive(Message, Debug)]
pub struct ClipFinished;

/// The playback thread.
#[derive(Resource)]
pub struct Player {
    commands: Sender<Command>,
    shared: Arc<Shared>,
}

impl Player {
    /// Starts the thread that owns the audio device.
    #[must_use]
    pub fn spawn() -> Self {
        let (commands, inbox) = channel();
        let shared = Arc::new(Shared::default());
        let reported = Arc::clone(&shared);
        thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                outlived_here();
                sink::run(&inbox, &reported);
            })
            .expect("spawning the playback thread");
        Self { commands, shared }
    }

    /// A player with no thread behind it, for a test with no audio device.
    #[cfg(test)]
    pub fn silent() -> Self {
        let (commands, _) = channel();
        Self {
            commands,
            shared: Arc::new(Shared::default()),
        }
    }

    /// Plays a clip at `speed` times as fast, cutting off whatever is
    /// still playing, with `silence` around it. A command is dropped rather
    /// than mourned if the thread has died, since a reader with no sound is
    /// still a reader.
    ///
    /// The silence is in the clip's own buffer rather than a wait outside
    /// it, so what holds, moves or stops a clip does it to the silence too.
    pub fn play(&self, clip: Clip, speed: f32, silence: Silence) {
        #[cfg(test)]
        {
            self.shared.plays.fetch_add(1, Ordering::Relaxed);
            *self.shared.silence.lock().expect("unpoisoned") = silence;
        }
        self.publish(Duration::ZERO);
        self.send(Command::Play(clip, speed, silence));
    }

    /// The silence that went with the last clip handed over.
    #[cfg(test)]
    pub fn silence(&self) -> Silence {
        *self.shared.silence.lock().expect("unpoisoned")
    }

    /// How many clips were handed over to play.
    #[cfg(test)]
    pub fn plays(&self) -> usize {
        self.shared.plays.load(Ordering::Relaxed)
    }

    /// Plays a clip the same way, its end counted as no clip's: what a
    /// sample is played with, which carries no reading on.
    pub fn preview(&self, clip: Clip, speed: f32) {
        #[cfg(test)]
        self.shared.previews.fetch_add(1, Ordering::Relaxed);
        self.send(Command::Preview(clip, speed));
    }

    /// How many previews were asked for.
    #[cfg(test)]
    pub fn previews(&self) -> usize {
        self.shared.previews.load(Ordering::Relaxed)
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.send(Command::Resume);
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// Moves to `position` in the clip in the sink. The position is
    /// published at once rather than on the thread's next tick, so the
    /// word marked moves in the same frame.
    pub fn seek(&self, position: Duration) {
        self.publish(position);
        self.send(Command::Seek(position));
    }

    fn publish(&self, position: Duration) {
        self.shared
            .position
            .store(position.as_millis() as u64, Ordering::Relaxed);
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// Stands in for the thread, where a test has none.
    #[cfg(test)]
    pub fn pretend_finished(&self) {
        self.shared.completed.fetch_add(1, Ordering::Relaxed);
    }

    /// The same, for a clip that has reached this far.
    #[cfg(test)]
    pub fn pretend_position(&self, position: Duration) {
        self.publish(position);
    }
}

/// What is sounding, as the app sees it.
#[derive(Debug, Default, Resource)]
pub struct Playing {
    /// The sentence whose clip was handed to the player.
    span: Option<Range<usize>>,
    /// How long that clip sounds for.
    duration: Duration,
    /// Where the voice was in the sentence as that clip sounds, if its
    /// voice said.
    marks: Vec<Mark>,
    /// What is rested on around the sentence.
    rests: Rests,
}

/// How far the sink has reached into that clip.
///
/// Apart from [`Playing`] deliberately, for the reason [`crate::ui::reading::page::Flow`]
/// is apart from the page on screen: this changes every frame, and holding
/// the two together would mark what is sounding as changed sixty times a
/// second, rebuilding everything drawn from it.
#[derive(Debug, Default, Resource)]
pub struct Progress(Duration);

impl Progress {
    /// How far in the voice has reached.
    pub const fn reached(&self) -> Duration {
        self.0
    }

    /// Says that the sink was moved to `position`, ahead of the thread
    /// saying so.
    pub const fn reach(&mut self, position: Duration) {
        self.0 = position;
    }
}

impl Playing {
    /// The sentence being sounded, if one is.
    pub const fn span(&self) -> Option<&Range<usize>> {
        self.span.as_ref()
    }

    /// How long the clip in the sink sounds for.
    pub const fn duration(&self) -> Duration {
        self.duration
    }

    /// Where the voice is in the sentence as the clip sounds, in the
    /// sink's time. Empty for a clip whose voice did not say.
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Whether anything is in the sink: a sentence, or only pictures being
    /// rested on.
    pub fn is_sounding(&self) -> bool {
        self.span.is_some() || !self.rests.is_empty()
    }

    /// Which picture is being rested on `position` into the sink.
    pub fn picture_at(&self, position: Duration) -> Option<Shown> {
        self.rests.picture_at(position, self.duration)
    }

    /// How far into the sink the sentence starts.
    pub fn lead(&self) -> Duration {
        self.rests.lead()
    }

    /// Says that the sink was handed `rests` and no sentence.
    pub fn resting(&mut self, rests: Rests) {
        self.stopped();
        self.rests = rests;
    }

    /// Says that `span` was handed to the player, to sound for `duration`
    /// and reach each of `marks` when it says, with `rests` around it.
    pub fn started(
        &mut self,
        span: Range<usize>,
        duration: Duration,
        marks: Vec<Mark>,
        rests: Rests,
    ) {
        self.span = Some(span);
        self.duration = duration;
        self.marks = marks;
        self.rests = rests;
    }

    /// Says that nothing is sounding.
    pub fn stopped(&mut self) {
        self.span = None;
        self.duration = Duration::ZERO;
        self.marks.clear();
        self.rests = Rests::default();
    }
}

/// Turns a clip reaching its end into a message, which is what carries a
/// reading onward.
pub fn follow_player(
    player: Res<Player>,
    mut playing: ResMut<Playing>,
    mut progress: ResMut<Progress>,
    mut finished: MessageWriter<ClipFinished>,
    mut seen: Local<usize>,
) {
    let completed = player.shared.completed.load(Ordering::Relaxed);
    if completed != *seen {
        *seen = completed;
        playing.stopped();
        progress.0 = Duration::ZERO;
        finished.write(ClipFinished);
        return;
    }
    if !playing.is_sounding() {
        return;
    }
    let reached = Duration::from_millis(player.shared.position.load(Ordering::Relaxed));
    if reached != progress.0 {
        progress.0 = reached;
    }
}
