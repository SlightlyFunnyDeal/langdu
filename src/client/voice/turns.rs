//! What a page's worker is asked, a sentence at a time, and what the app is
//! told of it: the synthesis thread's side of the channels, with nobody
//! waiting on them.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use rust_i18n::t;

use crate::client::voice::serve::{PrimeVoice, unspeakable};
use crate::client::voice::{Reply, Request, Signals};
use crate::client::wake::Waking;
use crate::common::batch::Batch;
use crate::common::clip::Spoken;

/// Where the worker is with the voice.
#[derive(Debug)]
enum Standing {
    Opening,
    Open,
    /// It would not read, for the reason kept.
    Lost(String),
}

/// A sentence to be said next.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Turn {
    pub(super) speaker: String,
    pub(super) sentence: String,
}

/// The app has let go of the voice.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HungUp;

/// One thread's ends of the channels, and the pass it is in.
pub(super) struct Turns {
    inbox: Receiver<Request>,
    outbox: Waking<Reply>,
    signals: Arc<Signals>,
    standing: Standing,
    /// Who reads the pass.
    speaker: String,
    /// The pass's sentences yet to be asked for.
    left: VecDeque<String>,
    /// The sentence asked for, and the number it was asked under.
    asked: Option<(u32, String)>,
}

impl Turns {
    /// Over these ends of the channels, the voice yet to be read.
    pub(super) const fn new(
        inbox: Receiver<Request>,
        outbox: Waking<Reply>,
        signals: Arc<Signals>,
    ) -> Self {
        Self {
            inbox,
            outbox,
            signals,
            standing: Standing::Opening,
            speaker: String::new(),
            left: VecDeque::new(),
            asked: None,
        }
    }

    /// Says how reading the voice went.
    pub(super) fn opened(&mut self, how: Result<(), String>) {
        if !matches!(self.standing, Standing::Opening) {
            return;
        }
        self.standing = match &how {
            Ok(()) => Standing::Open,
            Err(why) => Standing::Lost(why.clone()),
        };
        let _ = self
            .outbox
            .send(Reply::Loaded(how.map(|()| PrimeVoice::RATE)));
    }

    /// Takes up what the app has asked since the last look, and gives what is
    /// to be said now, asked for under `number`: nothing while the last
    /// sentence is being said.
    pub(super) fn look(&mut self, number: u32) -> Result<Option<Turn>, HungUp> {
        if self.signals.is_hanging_up() {
            return Err(HungUp);
        }
        if self.is_in_a_pass() && self.signals.is_abandoned() {
            self.left.clear();
            self.asked = None;
            self.tell(Reply::Cancelled)?;
        }
        if !self.is_in_a_pass() && !matches!(self.standing, Standing::Opening) {
            match self.inbox.try_recv() {
                Ok(request) => self.begin(request)?,
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => return Err(HungUp),
            }
        }
        if self.asked.is_some() {
            return Ok(None);
        }
        let Some(sentence) = self.left.pop_front() else {
            return Ok(None);
        };
        self.asked = Some((number, sentence.clone()));
        let speaker = self.speaker.clone();
        Ok(Some(Turn { speaker, sentence }))
    }

    /// Whether the sentence asked for under `number` is this one's, and still
    /// wanted.
    pub(super) fn is_for(&self, number: u32) -> bool {
        matches!(self.asked, Some((asked, _)) if asked == number)
    }

    /// Says how the sentence asked for came out.
    pub(super) fn spoke(&mut self, spoken: Result<Spoken, String>) {
        if let Some((_, sentence)) = self.asked.take() {
            let spoken = spoken.map_err(|why| unspeakable(&sentence, why));
            let _ = self.outbox.send(Reply::Spoke(sentence, spoken));
        }
    }

    fn is_in_a_pass(&self) -> bool {
        self.asked.is_some() || !self.left.is_empty()
    }

    fn begin(&mut self, request: Request) -> Result<(), HungUp> {
        self.signals.take_abandonment();
        match (request.batch, &self.standing) {
            (Batch::Speak(_), Standing::Lost(why)) => self.tell(Reply::Abandoned(why.clone())),
            (Batch::Speak(sentences), _) => {
                self.speaker = request.speaker;
                self.left = sentences.into();
                Ok(())
            }
            (Batch::Translate(_) | Batch::Retranslate(_), _) => {
                let why = t!("voice.no-translator").into_owned();
                self.tell(Reply::TranslatorLost(why))
            }
        }
    }

    fn tell(&self, reply: Reply) -> Result<(), HungUp> {
        self.outbox.send(reply).map_err(|_| HungUp)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use super::*;
    use crate::client::fixtures::fixture_spoken;
    use crate::client::wake;

    /// The app's ends of the channels, beside the turns taken on the others,
    /// the voice read.
    struct App {
        requests: Sender<Request>,
        replies: Receiver<Reply>,
        signals: Arc<Signals>,
        turns: Turns,
    }

    impl App {
        fn with_a_voice() -> Self {
            let (requests, inbox) = channel();
            let (outbox, replies) = wake::channel();
            let signals = Arc::new(Signals::default());
            let mut turns = Turns::new(inbox, outbox, Arc::clone(&signals));
            turns.opened(Ok(()));
            assert!(matches!(replies.try_recv(), Ok(Reply::Loaded(Ok(_)))));
            Self {
                requests,
                replies,
                signals,
                turns,
            }
        }

        fn asks(&self, batch: Batch) {
            let request = Request {
                speaker: "xinran".to_owned(),
                batch,
                reader: None,
            };
            self.requests.send(request).expect("it is listening");
        }

        fn asks_to_speak(&self, sentences: &[&str]) {
            let sentences = sentences.iter().map(ToString::to_string).collect();
            self.asks(Batch::Speak(sentences));
        }

        /// What is to be said now.
        fn turn(&mut self, number: u32) -> Option<String> {
            let turn = self.turns.look(number).expect("the app is there");
            turn.map(|turn| turn.sentence)
        }

        fn heard(&self) -> Reply {
            self.replies.try_recv().expect("something was said")
        }
    }

    #[test]
    fn a_pass_is_said_a_sentence_at_a_time() {
        let mut app = App::with_a_voice();
        app.asks_to_speak(&["甲。", "乙。"]);

        assert_eq!(app.turn(1).as_deref(), Some("甲。"));
        assert_eq!(app.turn(2), None, "the first is still being said");
        assert!(app.turns.is_for(1) && !app.turns.is_for(2));
        app.turns.spoke(Ok(fixture_spoken(&[0.1; 2_400])));
        assert!(matches!(app.heard(), Reply::Spoke(said, Ok(_)) if said == "甲。"));

        assert_eq!(app.turn(2).as_deref(), Some("乙。"));
        app.turns.spoke(Err("a reason".to_owned()));
        assert!(matches!(app.heard(), Reply::Spoke(said, Err(_)) if said == "乙。"));
        assert_eq!(app.turn(3), None);
    }

    #[test]
    fn a_pass_given_up_on_is_cancelled_and_its_late_sentence_unheard() {
        let mut app = App::with_a_voice();
        app.asks_to_speak(&["甲。", "乙。"]);
        app.turn(1);
        app.signals.abandon();

        assert_eq!(app.turn(2), None);
        assert!(matches!(app.heard(), Reply::Cancelled));
        assert!(!app.turns.is_for(1), "the late sentence would be kept");

        app.asks_to_speak(&["丙。"]);
        assert_eq!(app.turn(2).as_deref(), Some("丙。"));
    }

    #[test]
    fn a_voice_that_would_not_read_gives_up_on_every_pass() {
        let mut app = App::with_a_voice();
        app.turns.standing = Standing::Opening;
        app.asks_to_speak(&["甲。"]);
        assert_eq!(app.turn(1), None, "it is not read yet");

        app.turns.opened(Err("a reason".to_owned()));
        assert!(matches!(app.heard(), Reply::Loaded(Err(_))));
        assert_eq!(app.turn(1), None);
        assert!(matches!(app.heard(), Reply::Abandoned(why) if why == "a reason"));
    }

    #[test]
    fn what_a_page_cannot_translate_is_refused() {
        let mut app = App::with_a_voice();
        app.asks(Batch::Translate(vec!["甲。".to_owned()]));

        assert_eq!(app.turn(1), None);
        assert!(matches!(app.heard(), Reply::TranslatorLost(_)));
    }

    #[test]
    fn a_voice_the_app_let_go_of_is_over() {
        let app = App::with_a_voice();
        let mut turns = app.turns;
        drop(app.requests);
        assert_eq!(turns.look(1), Err(HungUp));
    }
}
