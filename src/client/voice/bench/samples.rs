//! Writes the samples the voice picker ships with: [`SAMPLE`] by each of
//! Qwen3's speakers, as the reader would hear it, from a seed of their own.
//!
//! Run when the sentence or the checkpoint changes. Listen to what it writes
//! before keeping it: where a take is a poor one, give its speaker another
//! seed below, and name them in `LANGDU_SAMPLE_SPEAKER` to write theirs alone.
//!
//! ```text
//! cargo test --release client::voice::bench::samples:: -- --ignored --nocapture
//! ```

use std::path::Path;

use super::synthesis::load;
use crate::client::device::{device_trouble, voice_device};
use crate::client::files::write_whole;
use crate::client::voice::serve::samples;
use crate::client::voice::{SAMPLE, VoiceKind};
use crate::common::clip::Spoken;
use crate::common::voice::LANGUAGE;
use crate::tts::{Sampling, SpeechOptions};

/// Where the clips the picker is built with are kept.
const SAMPLES: &str = "assets/samples/qwen3";

/// Who is spoken, and the seed their take is drawn from.
const SEEDS: [(&str, u64); 9] = [
    ("vivian", 1),
    ("serena", 1),
    ("ono_anna", 1),
    ("sohee", 1),
    ("uncle_fu", 1),
    ("dylan", 1),
    ("eric", 1),
    ("ryan", 1),
    ("aiden", 1),
];

#[test]
#[ignore = "writes the shipped samples, run by hand with the fetched Qwen3 voice"]
fn every_speaker_s_sample_is_written() {
    let only = std::env::var("LANGDU_SAMPLE_SPEAKER").ok();
    if let Some(only) = &only {
        assert!(SEEDS.iter().any(|(speaker, _)| speaker == only), "{only}?");
    }
    let models = Path::new(VoiceKind::Qwen3.default_models());
    let (device, _) = voice_device(false).expect("the graphics device opens");
    let voice = load(models, &device);

    for (speaker, seed) in SEEDS {
        if only.as_deref().is_some_and(|only| only != speaker) {
            continue;
        }
        let options = SpeechOptions {
            speaker: Some(speaker.to_owned()),
            language: Some(LANGUAGE.to_owned()),
            sampling: Sampling {
                seed: Some(seed),
                ..Sampling::default()
            },
        };
        let audio = voice.say(SAMPLE, &options).expect("it speaks");
        let samples = samples(audio).expect("the device answers");
        assert_eq!(device_trouble(), None, "{speaker} was spoiled");
        let spoken = Spoken::of(&samples, voice.sample_rate()).expect("it encodes");
        println!(
            "{speaker}, seed {seed}: {:.1}s, {} bytes",
            spoken.lasting().as_secs_f64(),
            spoken.encoded().len()
        );
        let clip = Path::new(SAMPLES).join(format!("{speaker}.opus"));
        write_whole(&clip, spoken.encoded()).expect("the clip is written");
    }
}
