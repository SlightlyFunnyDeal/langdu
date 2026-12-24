//! What the voice is handed, and the voice itself against the downloaded
//! files, which no CI run has.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::common::batch::Batch;
use crate::reader::Reader;
use crate::tts::kokoro::text::Text;
use burn::prelude::Device;

use super::{KokoroVoice, LEXICONS, RULES, spoken_words, tones};
use crate::client::fixtures::fixture_reader;
use crate::client::voice::serve::tests::{
    SHORT_SENTENCE_SECONDS, assert_speaks, fixture_checkpoints,
};
use crate::client::voice::serve::{Serving, serve, slices, voice_file, voice_files};
use crate::client::voice::{Checkpoints, MODEL_CONFIG, Reply, Request, Signals, VoiceKind};
use crate::client::wake;

/// Traditional throughout, with a word the voice's lexicons hold only in
/// Simplified and a percentage it would otherwise skip.
const SENTENCE: &str = "銀行利率上調了1.5%。";
const THREE: [&str; 3] = ["今天天氣很好。", "颱風預計週三登陸。", "音樂會延期舉行。"];

/// Long enough for a cold load and a translation on the CPU.
const PATIENCE: Duration = Duration::from_mins(5);

/// 漲 is not in the fixture dictionary, so it reaches the voice folded, a
/// word at a time.
#[test]
fn the_voice_is_handed_each_word_in_simplified_where_it_was_cut() {
    let reader = fixture_reader();
    let (spans, words) = spoken_words(&reader, "漲了1.5%。");

    assert_eq!(words, ["涨", "了", "1", ".", "5", "%", "。"]);
    assert_eq!(spans.last(), Some(&(10..13)));
}

/// 一 and 不 before the next word, a third tone before a third but not
/// across a mark, a character Simplified merges into another, and nothing
/// where the voice's own tone stands.
#[test]
fn the_voice_is_told_the_tones_its_neighbours_and_simplified_change() {
    let cedict = "不 不 [bu4] /no/\n是 是 [shi4] /is/\n很 很 [hen3] /very/\n有 有 [you3] /has/\n\
        隻 只 [zhi1] /one of a pair/\n只 只 [zhi3] /only/\n三 三 [san1] /three/\n";
    let reader = Reader::load(cedict.as_bytes()).expect("the dictionary parses");
    let told = |sentence: &str| {
        let (spans, words) = spoken_words(&reader, sentence);
        let words: Vec<&str> = words.iter().map(Cow::as_ref).collect();
        tones(&reader, sentence, &spans, &words)
    };

    assert_eq!(told("不是。"), [Some(2), None, None]);
    assert_eq!(told("很有"), [Some(2), None]);
    assert_eq!(told("很，有"), [None; 3]);
    assert_eq!(told("三隻"), [None, Some(1)]);
    assert_eq!(told("只有"), [Some(2), None]);
}

/// Traditional sentences, each beside the phonemes sherpa-onnx 2.0.3 read it
/// as once it was in Simplified, its percentages spelled out and its
/// brackets commas, and the voice's rules had been through it.
const READ_BY_SHERPA: &str = include_str!("../../../../../tests/fixtures/kokoro-tokens.tsv");

/// What a sentence is read as is what sherpa read it as, for sentences
/// none of whose clauses is long enough for sherpa to have cut.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn a_sentence_is_read_as_the_phonemes_sherpa_read_it_as() {
    let (reader, text) = fetched_front_end();
    for line in READ_BY_SHERPA.lines() {
        let (sentence, ids) = line.split_once('\t').expect("a sentence and its ids");
        let ids: Vec<u32> = ids
            .split(' ')
            .map(|id| id.parse().expect("a phoneme id"))
            .collect();
        let (_, words) = spoken_words(&reader, sentence);
        let words: Vec<&str> = words.iter().map(Cow::as_ref).collect();
        assert_eq!(text.spell(&words, &[]).ids, ids, "for {sentence}");
    }
}

/// CC-CEDICT, and what the fetched voice reads a sentence by.
fn fetched_front_end() -> (Reader, Text) {
    let checkpoints = fixture_checkpoints(VoiceKind::Kokoro, VoiceKind::Kokoro.default_speaker());
    let read = |names: &[&str]| voice_files(&checkpoints, names).expect("run langdu fetch");
    let (lexicons, rules) = (read(&LEXICONS), read(&RULES));
    let text = Text::read(&fetched_config(), &slices(&lexicons), &slices(&rules));
    let text = text.expect("the front end");
    let dictionary = crate::dictionary::built_in_cedict().expect("the dictionary");
    (Reader::load(&dictionary).expect("a dictionary"), text)
}

fn fetched_config() -> Vec<u8> {
    let checkpoints = fixture_checkpoints(VoiceKind::Kokoro, VoiceKind::Kokoro.default_speaker());
    voice_file(&checkpoints, MODEL_CONFIG).expect("run langdu fetch")
}

/// The tones the voice comes to say, its own where it is told none.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn a_sentence_is_said_in_the_tones_its_words_give_each_other() {
    let (reader, text) = fetched_front_end();
    let config: serde_json::Value =
        serde_json::from_slice(&fetched_config()).expect("a configuration");
    let digit_of = |id: u32| {
        "12345"
            .chars()
            .find(|tone| config["vocab"][tone.to_string()] == id)
    };

    for (sentence, expected) in [
        ("你很有錢", "3232"),
        ("我很好", "323"),
        ("老虎很大", "2234"),
        ("這是一件大事", "442444"),
        ("這個一點都不貴", "4543124"),
        ("統一是", "314"),
        ("第一天", "411"),
        ("一個人", "252"),
        ("三隻", "11"),
        ("有一百塊", "3434"),
    ] {
        let (spans, words) = spoken_words(&reader, sentence);
        let words: Vec<&str> = words.iter().map(Cow::as_ref).collect();
        let spelled = text.spell(&words, &tones(&reader, sentence, &spans, &words));
        let said: String = spelled.ids.into_iter().filter_map(digit_of).collect();
        assert_eq!(said, expected, "{sentence}");
    }
}

/// The thread, serving Kokoro from where `langdu fetch` leaves it.
struct Served {
    requests: Sender<Request>,
    speaker: String,
    replies: Receiver<Reply>,
    signals: Arc<Signals>,
    thread: JoinHandle<()>,
}

impl Served {
    fn start(speaker: &str) -> Self {
        let checkpoints = fixture_checkpoints(VoiceKind::Kokoro, speaker);
        let (requests, inbox) = channel();
        let (outbox, replies) = wake::channel();
        let signals = Arc::new(Signals::default());
        let served = Arc::clone(&signals);
        let thread = thread::spawn(move || {
            let serving = Serving::new(&checkpoints, &inbox, &outbox, &served);
            serve(Device::flex(), fixture_reader(), &serving);
        });
        Self {
            requests,
            speaker: speaker.to_owned(),
            replies,
            signals,
            thread,
        }
    }

    fn next(&self) -> Reply {
        self.replies
            .recv_timeout(PATIENCE)
            .expect("the thread answers")
    }

    fn ask(&self, batch: Batch) {
        let speaker = self.speaker.clone();
        let request = Request {
            speaker,
            batch,
            reader: None,
        };
        self.requests
            .send(request)
            .expect("the thread is listening");
    }

    fn stop(self) {
        drop(self.requests);
        self.thread.join().expect("the thread ends");
    }
}

/// Loads at the rate clips are kept at, reads a Traditional sentence with
/// a percentage under its own name, and still translates beside it.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh and models/qwen3-0.6b"]
fn it_speaks_and_translates_beside_it() {
    let served = Served::start(VoiceKind::Kokoro.default_speaker());
    assert!(matches!(
        served.next(),
        Reply::Loaded(Ok(KokoroVoice::RATE))
    ));

    served.ask(Batch::Speak(vec![SENTENCE.to_owned()]));
    let Reply::Spoke(sentence, spoken) = served.next() else {
        panic!("the sentence was not answered");
    };
    assert_eq!(sentence, SENTENCE, "the clip is named by what was asked");
    let spoken = spoken.expect("it speaks");
    assert_eq!(spoken.sample_rate(), KokoroVoice::RATE);
    assert_speaks(&spoken, SHORT_SENTENCE_SECONDS);

    served.ask(Batch::Translate(vec![SENTENCE.to_owned()]));
    let Reply::Translated(sentence, english) = served.next() else {
        panic!("the translation was not answered");
    };
    assert_eq!(sentence, SENTENCE);
    assert!(english.expect("it translates").is_ascii());

    served.stop();
}

/// A batch cancelled after its first sentence speaks no third one.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn it_stops_between_sentences() {
    let served = Served::start(VoiceKind::Kokoro.default_speaker());
    assert!(matches!(served.next(), Reply::Loaded(Ok(_))));

    served.ask(Batch::Speak(THREE.map(str::to_owned).to_vec()));
    assert!(matches!(served.next(), Reply::Spoke(..)));
    served.signals.abandon();
    loop {
        match served.next() {
            Reply::Spoke(sentence, _) => assert_ne!(sentence, THREE[2], "it read on"),
            Reply::Cancelled => break,
            _ => panic!("the cancelled pass ended some other way"),
        }
    }

    served.stop();
}

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn it_refuses_a_speaker_it_lacks() {
    let served = Served::start("999");
    assert!(matches!(served.next(), Reply::Loaded(Err(_))));
    served.stop();
}

/// Sentences with a pause in each, at a comma.
const PAUSED: [&str; 3] = [
    "今天天氣很好，我們去公園走走吧。",
    "颱風預計週三登陸，請大家小心。",
    "音樂會延期舉行，門票照常有效。",
];

/// What a clip's loudness is measured over, and how much of it after a
/// word is left the pause is looked for in.
const LOUDNESS_FRAME: Duration = Duration::from_millis(10);
const PAUSE: Duration = Duration::from_millis(20);

fn loudness(samples: &[i16]) -> f64 {
    let power: f64 = samples
        .iter()
        .map(|&sample| f64::from(sample).powi(2))
        .sum();
    (power / samples.len().max(1) as f64).sqrt()
}

/// The voice pauses at a comma, so the word before one is left where the
/// clip goes quieter than it mostly is: the mark is where the voice is.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn a_word_before_a_comma_is_left_where_the_voice_goes_quiet() {
    let dictionary = crate::dictionary::built_in_cedict().expect("the dictionary");
    let reader = Arc::new(Reader::load(&dictionary).expect("a dictionary"));
    let speaker = VoiceKind::Kokoro.default_speaker();
    let checkpoints = fixture_checkpoints(VoiceKind::Kokoro, speaker);
    let voice = KokoroVoice::open(&checkpoints, Arc::clone(&reader)).expect("the voice");
    let samples_a_milli = KokoroVoice::RATE as usize / 1000;
    let frame = LOUDNESS_FRAME.as_millis() as usize * samples_a_milli;

    for sentence in PAUSED {
        let spoken = voice.say(sentence, 0).expect("it speaks");
        let samples = spoken.samples();
        let mut frames: Vec<f64> = samples.chunks(frame).map(loudness).collect();
        frames.sort_by(f64::total_cmp);
        let median = frames[frames.len() / 2];
        let spans = reader.words(sentence);
        assert_eq!(spoken.marks().len(), spans.len());
        let before_commas = spans.windows(2).zip(spoken.marks());
        for (pair, mark) in before_commas.filter(|(pair, _)| &sentence[pair[1].clone()] == "，") {
            assert_eq!(mark.byte as usize, pair[0].end);
            let left = mark.millis as usize * samples_a_milli;
            let pause = &samples[left..left + PAUSE.as_millis() as usize * samples_a_milli];
            assert!(
                loudness(pause) < median,
                "{sentence}: {} at {}ms is {:.0} against {median:.0}",
                &sentence[pair[0].clone()],
                mark.millis,
                loudness(pause)
            );
        }
    }
}

/// A voice's file that is missing is said to be missing, with what fetches
/// it; one that is there and would not read says why, which a reader told
/// to fetch what they already have could not work out.
#[test]
fn a_voice_file_that_would_not_read_is_not_called_missing() {
    let dir = crate::client::fixtures::temp_dir("voice-file-unreadable");
    std::fs::create_dir_all(dir.join(MODEL_CONFIG)).expect("a directory");
    let checkpoints = Checkpoints {
        models: dir.clone(),
        ..fixture_checkpoints(VoiceKind::Kokoro, VoiceKind::Kokoro.default_speaker())
    };

    let unreadable = voice_file(&checkpoints, MODEL_CONFIG).expect_err("a directory is not a file");
    let missing = voice_file(&checkpoints, "voices.bin").expect_err("there is none");

    // By the operating system's words, which no locale changes.
    assert!(unreadable.contains("os error"), "{unreadable}");
    assert!(!missing.contains("os error"), "{missing}");
    let _ = std::fs::remove_dir_all(dir);
}
