//! What the thread said, kept: each answer in the cache it belongs to, and
//! what it says of either model.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::common::clip::Spoken;
use rust_i18n::t;

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::voice::{Replies, Reply, Speech, TranslatorState, VoiceState};

/// Whether the reader was told the models are kept off the chip: the
/// verdict holds for the process, and each voice switched to starts a
/// thread that reaches it again.
static TOLD_OFF_THE_CHIP: AtomicBool = AtomicBool::new(false);

/// Which caches a look at the replies gave anything to.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    /// Whether a clip was kept.
    pub clips: bool,
    /// Whether an English line was.
    pub translations: bool,
}

impl Speech {
    /// Waits for the thread to say something, or to let go of the channel,
    /// for a caller with nothing else to do until it has.
    #[must_use]
    pub fn wait_reply(&self) -> Replies {
        let said = self.replies.lock().ok().and_then(|it| it.recv().ok());
        Replies {
            lost: said.is_none(),
            replies: said.into_iter().collect(),
        }
    }

    /// Keeps what [`Speech::take_replies`] or [`Speech::wait_reply`] took:
    /// each clip and each English line in the cache it belongs to, and what
    /// it says of either model.
    /// Answers with which caches were given anything.
    pub fn keep(
        &mut self,
        taken: Replies,
        clips: &mut ClipCache,
        translations: &mut TranslationCache,
    ) -> Stored {
        let mut stored = Stored::default();
        for reply in taken.replies {
            match reply {
                Reply::Loaded(Ok(_)) => self.state = VoiceState::Ready,
                // The thread goes on serving the translator.
                Reply::Loaded(Err(message)) => self.state = VoiceState::Failed(message),
                // A sentence left outstanding is one the reader waits on for
                // good: nothing asks while the thread is busy.
                Reply::Abandoned(message) => {
                    self.outstanding.clear();
                    self.trouble = Some(message);
                }
                // The app's own doing, so there is nothing to report and
                // nothing to hold against either model.
                Reply::Cancelled => self.outstanding.clear(),
                // Ahead of what a row of the same batch reported, which the
                // reader would be told first and could not act on.
                Reply::Lost(why) => {
                    self.trouble = None;
                    self.failed(why);
                }
                // The voice is untouched: a card that will not hold one model
                // may still be holding the other.
                Reply::TranslatorLost(why) => {
                    self.outstanding.clear();
                    self.translator = TranslatorState::Failed(why);
                    self.trouble = Some(t!("voice.translator-unloadable").into_owned());
                }
                // A step of eight rows on the CPU would keep the first
                // sentence waiting on all eight.
                Reply::OnCpu(rows) => {
                    self.batch = rows;
                    self.speaking = self.speaking.min(rows);
                    if !TOLD_OFF_THE_CHIP.swap(true, Ordering::Relaxed) {
                        self.trouble = Some(t!("device.chip-on-cpu").into_owned());
                    }
                }
                Reply::Spoke(sentence, spoken) => {
                    stored.clips |= self.spoke(sentence, spoken, clips);
                }
                Reply::Translated(sentence, english) => {
                    stored.translations |= self.translated(sentence, english, translations);
                }
            }
        }
        // Losing the channel is the only sign of a thread that died rather
        // than returned, and burn panics on some device failures.
        if taken.lost && !self.ended {
            self.failed(t!("voice.thread-ended").into_owned());
        }
        stored
    }

    /// Records that the thread is gone, whatever it was doing.
    ///
    /// The translator goes with it: it is read on that thread, so a thread
    /// that ended will never answer for one however good the checkpoint
    /// is, and saying so keeps a command from being offered for work
    /// nothing can do. A voice that had already failed keeps its reason.
    pub(super) fn failed(&mut self, why: String) {
        self.outstanding.clear();
        self.ended = true;
        self.translator = TranslatorState::Failed(why.clone());
        if !matches!(self.state, VoiceState::Failed(_)) {
            self.state = VoiceState::Failed(why);
        }
    }

    /// One row of a batch to speak, answering whether its clip was kept.
    fn spoke(
        &mut self,
        sentence: String,
        spoken: Result<Spoken, String>,
        clips: &mut ClipCache,
    ) -> bool {
        self.outstanding.remove(&sentence);
        match (spoken, &self.state) {
            (Ok(spoken), VoiceState::Ready) if self.is_sampling => {
                self.sampled.push((self.asked_as.clone(), spoken));
            }
            (Ok(spoken), VoiceState::Ready) if self.asked_as == self.speaker => {
                clips.insert(sentence, spoken);
                return true;
            }
            (Err(message), _) => self.trouble = Some(message),
            _ => (),
        }
        false
    }

    /// One row of a batch to translate, answering whether its English was
    /// kept.
    fn translated(
        &mut self,
        sentence: String,
        english: Result<String, String>,
        translations: &mut TranslationCache,
    ) -> bool {
        self.outstanding.remove(&sentence);
        match (english, &self.translator) {
            (Ok(english), TranslatorState::Usable) => {
                translations.insert(sentence, english);
                return true;
            }
            (Err(message), _) => self.trouble = Some(message),
            _ => (),
        }
        false
    }
}
