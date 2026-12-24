//! What the thread is asked: a batch for the reading, or a speaker's
//! sample - one fixed sentence in their voice, kept apart from the
//! reading's clips, so a reader hears who they would pick.

use crate::common::batch::Batch;
use crate::common::clip::Spoken;

use rust_i18n::t;

use crate::client::voice::{Request, Speech, VoiceState};

/// What every sample says, the ones built in among them, which
/// `client::voice::bench::samples` writes again for another sentence.
pub const SAMPLE: &str = "今天天氣很好，我們去公園走走吧。";

impl Speech {
    /// Asks for a batch, if the model it wants can answer and the thread is
    /// idle, and answers with the sentences it actually asked for.
    ///
    /// They are answered in one pass rather than in turn, which is what
    /// makes the whole batch cost a device little more than its longest
    /// row. The trim is on the way in, so the rule holds wherever the batch
    /// was composed - and what comes back is what a caller waiting on the
    /// pass is owed answers for.
    pub fn ask(&mut self, batch: Batch) -> Vec<String> {
        self.send(batch, self.speaker.clone(), false)
    }

    /// Asks for `batch` read as `speaker`, a sample's pass or the reading's.
    fn send(&mut self, batch: Batch, speaker: String, is_sampling: bool) -> Vec<String> {
        if !self.can_answer(&batch) || !self.is_idle() || batch.is_empty() {
            return Vec::new();
        }
        let rows = match &batch {
            Batch::Speak(_) => self.speaking,
            Batch::Translate(_) | Batch::Retranslate(_) => self.batch,
        };
        let batch = batch.trimmed(rows);
        let asked = batch.sentences().to_vec();
        self.trouble = None;
        self.outstanding = asked.iter().cloned().collect();
        self.asked_as.clone_from(&speaker);
        self.is_sampling = is_sampling;
        let reader = self.rereading.take();
        let request = Request {
            speaker,
            batch,
            reader,
        };
        if self.requests.send(request).is_err() {
            self.failed(t!("voice.thread-ended").into_owned());
            return Vec::new();
        }
        asked
    }

    /// Whether the model this batch wants is one that will answer.
    const fn can_answer(&self, batch: &Batch) -> bool {
        match batch {
            Batch::Speak(_) => matches!(self.state, VoiceState::Ready),
            // The translator is read only when one is asked, so a usable
            // one answers once the thread is past its opening read.
            Batch::Translate(_) | Batch::Retranslate(_) => {
                self.is_serving() && self.translator.is_usable()
            }
        }
    }

    /// Whether the thread is past its opening read and still there, which
    /// a voice that failed to load leaves it: it is still translating.
    #[must_use]
    pub const fn is_serving(&self) -> bool {
        !matches!(self.state, VoiceState::Loading) && !self.ended
    }

    /// Asks for `speaker`'s sample, answering whether the thread took it:
    /// it takes nothing while a pass is in flight or the voice is not
    /// ready.
    pub fn ask_sample(&mut self, speaker: &str) -> bool {
        if !self.is_idle() {
            return false;
        }
        let sample = Batch::Speak(vec![SAMPLE.to_owned()]);
        !self.send(sample, speaker.to_owned(), true).is_empty()
    }

    /// Whether a sample has been spoken since the last look, which is asked
    /// before taking them so a frame with none takes nothing.
    #[must_use]
    pub const fn has_samples(&self) -> bool {
        !self.sampled.is_empty()
    }

    /// The samples spoken since the last look, each by whom.
    #[must_use]
    pub fn take_samples(&mut self) -> Vec<(String, Spoken)> {
        std::mem::take(&mut self.sampled)
    }
}
