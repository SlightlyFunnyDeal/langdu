//! What Kokoro costs on the CPU, at a number of threads.
//!
//! The sentences are `LANGDU_BENCH_SENTENCES`, one a line, written as the
//! reader hands them to the voice, which is in Simplified, and each is also
//! written out as a WAV under `LANGDU_BENCH_WAVS` to listen to. Pin the run
//! to as many cores as `LANGDU_BENCH_THREADS` gives it, or the pool's
//! threads share them with everything else:
//!
//! ```text
//! LANGDU_BENCH_THREADS=2 LANGDU_BENCH_WAVS=<wav directory> \
//!   LANGDU_BENCH_SENTENCES=$'<sentence>\n<sentence>' taskset -c 0,2 \
//!   cargo test --release client::voice::bench::kokoro:: -- --ignored --nocapture
//! ```
//!
//! Real-time factor is synthesis wall time over the speech it produced, so
//! below one is faster than a reader can listen.

use std::path::Path;
use std::time::Instant;

use burn::prelude::Device;

use crate::client::voice::serve::kokoro::{LEXICONS, RULES, VOICES};
use crate::client::voice::{KOKORO_WEIGHTS, MODEL_CONFIG, VoiceKind};
use crate::tts::{Kokoro, KokoroFiles};

/// Where `langdu fetch kokoro` writes the upstream files.
const MODELS: &str = VoiceKind::Kokoro.default_models();

/// The speaker the recorded numbers were taken in, `zf_001`, and the pace
/// they were taken at, against the one the checkpoint was trained to.
const SPEAKER: usize = 3;
const PACE: f32 = 0.85;

/// Times each sentence is spoken, the fastest being the one reported.
const RUNS: usize = 5;

#[test]
#[ignore = "a benchmark, run by hand with the fetched Kokoro"]
fn what_kokoro_costs_on_the_cpu() {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let threads = given("LANGDU_BENCH_THREADS");
    let wavs = given("LANGDU_BENCH_WAVS");
    let sentences: Vec<String> = given("LANGDU_BENCH_SENTENCES")
        .lines()
        .map(str::to_owned)
        .collect();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.parse().expect("LANGDU_BENCH_THREADS is a count"))
        .build()
        .expect("a thread pool");
    pool.install(|| measure(Path::new(&wavs), &sentences));
}

fn loaded() -> Kokoro {
    let read = |file: &str| std::fs::read(Path::new(MODELS).join(file)).expect("run langdu fetch");
    let (lexicons, rules) = (LEXICONS.map(read), RULES.map(read));
    let files = KokoroFiles {
        config: &read(MODEL_CONFIG),
        weights: read(KOKORO_WEIGHTS),
        voices: &read(VOICES),
        lexicons: &lexicons.each_ref().map(Vec::as_slice),
        rules: &rules.each_ref().map(Vec::as_slice),
    };
    Kokoro::load(files, &Device::flex()).expect("the fetched voice")
}

/// Speaks each sentence, reporting what the fastest run of it cost.
fn measure(wavs: &Path, sentences: &[String]) {
    let kokoro = loaded();
    println!(
        "{} threads; fastest of {RUNS}",
        rayon::current_num_threads()
    );
    println!("sentence  speech  taken   RTF");
    let (mut spoken, mut taken) = (0.0, 0.0);
    for (number, sentence) in (1..).zip(sentences) {
        let say = || {
            let said = kokoro
                .say(&[sentence], &[], SPEAKER, PACE)
                .expect("a sentence");
            said.expect("words the lexicons hold")
        };
        let fastest = fastest(|| drop(say()));
        let samples: Vec<f32> = say().samples.into_data().iter().collect();
        let speech = samples.len() as f64 / f64::from(Kokoro::SAMPLE_RATE);
        println!(
            "{number:>8}  {speech:>5.2}s  {fastest:>4.2}s  {:>4.2}",
            fastest / speech
        );
        spoken += speech;
        taken += fastest;
        write_wav(&wavs.join(format!("{number}.wav")), &samples);
    }
    println!(
        "in all: {spoken:.2}s of speech in {taken:.2}s, RTF {:.2}",
        taken / spoken
    );
}

/// The seconds the fastest of [`RUNS`] runs took.
fn fastest(run: impl Fn()) -> f64 {
    (0..RUNS)
        .map(|_| {
            let began = Instant::now();
            run();
            began.elapsed()
        })
        .min()
        .expect("a run")
        .as_secs_f64()
}

fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: Kokoro::SAMPLE_RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).expect("a writable directory");
    for &sample in samples {
        writer.write_sample(sample).expect("a writable file");
    }
    writer.finalize().expect("a writable file");
}
