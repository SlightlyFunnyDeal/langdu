//! What a batch width costs, on either device.
//!
//! The efficiency work is judged against this rather than against a
//! recollection of it, so the sentences are fixed here and the only things
//! that vary are the width and the sampling: each width is timed greedy, the
//! run comparable across changes token for token, and sampled as the reader
//! samples, from a fixed seed. Every width is spoken both ways before any is
//! timed, since a shape met for the first time is compiled. Run it before and
//! after a change to the synthesis loop, on the GPU, or on the CPU with
//! `LANGDU_BENCH_CPU` set:
//!
//! ```text
//! cargo test --release client::voice::bench::synthesis:: -- --ignored --nocapture
//! ```
//!
//! Real-time factor is synthesis wall time over the speech it produced, so
//! below one is faster than a reader can listen. A batch runs as long as its
//! longest sentence, so wall time over that sentence is what compares two
//! sampled runs, whose seed draws sentences of different lengths when the
//! draw changes.

use std::path::{Path, PathBuf};
use std::time::Instant;

use burn::prelude::Device;

use crate::client::voice::serve::resident::{
    MODEL_WEIGHTS, SPEECH_CONFIG, SPEECH_WEIGHTS, TOKENIZER,
};
use crate::client::voice::{MODEL_CONFIG, VoiceKind};
use crate::tts::{Narrowing, Sampling, SpeechOptions, Voice, VoiceFiles};

/// Where `langdu fetch` writes the checkpoint.
const MODELS: &str = VoiceKind::Qwen3.default_models();

/// The voice and language the recorded numbers were taken in.
const SPEAKER: &str = "vivian";
const LANGUAGE: &str = "chinese";

/// Frames to allow one sentence, which no sentence here reaches.
const MAX_FRAMES: usize = 256;

/// Seeds the sampled pass, so that two runs of one build draw alike.
const SEED: u64 = 7;

/// The widths measured, each speaking that many of the sentences below.
const WIDTHS: [usize; 4] = [1, 2, 4, 8];

/// Sentences of unequal length, because a batch is padded to its longest and
/// a reader's text is never uniform.
const SENTENCES: [&str; 8] = [
    "今天天氣很好。",
    "我們去公園走走吧。",
    "他喜歡讀書。",
    "這本書寫得非常好，值得一讀。",
    "明天我要去買菜。",
    "她說她會準時到。",
    "這件事情需要再考慮一下。",
    "謝謝你的幫忙。",
];

#[test]
#[ignore = "a benchmark, run by hand with the fetched Qwen3 voice"]
fn what_a_batch_width_costs() {
    let models = PathBuf::from(MODELS);
    let on_cpu = std::env::var_os("LANGDU_BENCH_CPU").is_some();

    let device = if on_cpu {
        Device::flex()
    } else {
        // The chip the reader is kept off is still measured here, since this
        // is how its hang is reproduced.
        crate::client::device::graphics()
            .expect("the graphics device opens")
            .0
            .clone()
    };
    measure(&device, &models);
}

/// Speaks the sentences at each width in turn, reporting what each cost.
fn measure(device: &Device, models: &Path) {
    let voice = load(models, device);
    let rate = f64::from(voice.sample_rate());
    let passes = [
        ("greedy", options(Sampling::greedy())),
        (
            "sampled",
            options(Sampling {
                seed: Some(SEED),
                ..Sampling::default()
            }),
        ),
    ];

    for width in WIDTHS {
        for (_, options) in &passes {
            speak(&voice, width, options);
        }
    }

    for width in WIDTHS {
        for (name, options) in &passes {
            let started = Instant::now();
            let (samples, longest) = speak(&voice, width, options);

            let taken = started.elapsed().as_secs_f64();
            let spoken = samples as f64 / rate;
            println!(
                "{device:?} batch {width}, {name}: {taken:.1}s for {spoken:.1}s of speech, \
                 RTF {:.2}, {:.2} over the longest, {:.1}s a sentence",
                taken / spoken,
                taken * rate / longest as f64,
                taken / width as f64,
            );
        }
    }
}

/// The first `width` sentences spoken in one batch; the samples they made,
/// and the longest sentence's.
fn speak(voice: &Voice, width: usize, options: &SpeechOptions) -> (usize, usize) {
    let (mut samples, mut longest) = (0, 0);
    voice
        .say_each(
            &SENTENCES[..width],
            options,
            |_, audio| {
                let made = audio.expect("the row speaks").dims()[0];
                samples += made;
                longest = longest.max(made);
            },
            || true,
        )
        .expect("the batch speaks");
    (samples, longest)
}

fn options(sampling: Sampling) -> SpeechOptions {
    SpeechOptions {
        speaker: Some(SPEAKER.to_string()),
        language: Some(LANGUAGE.to_string()),
        sampling: Sampling {
            max_frames: MAX_FRAMES,
            ..sampling
        },
    }
}

pub(super) fn load(models: &Path, device: &Device) -> Voice {
    let read = |name: &str| {
        std::fs::read(models.join(name))
            .unwrap_or_else(|error| panic!("{name}: {error}; run langdu fetch"))
    };

    Voice::load(
        VoiceFiles {
            model_config: &read(MODEL_CONFIG),
            model_weights: read(MODEL_WEIGHTS),
            speech_config: &read(SPEECH_CONFIG),
            speech_weights: read(SPEECH_WEIGHTS),
            tokenizer: &read(TOKENIZER),
            narrowing: Narrowing::for_device(device),
        },
        device,
    )
    .expect("the checkpoint fills the voice")
}
