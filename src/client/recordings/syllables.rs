//! A word's numbered reading as the names of audio-cmn's syllable
//! recordings, each in the tone it is said in rather than the one the
//! dictionary writes.

use crate::reader::{Run, syllable_tone};

/// The syllables `word` is said in, from `pinyin`, its numbered reading
/// (`ni3 hao3`), named as audio-cmn names them (`ni2`, `hao3`): in lower
/// case, ü as `v`, and in the tone each is said in between the others.
/// `None` when a syllable carries no tone.
pub(super) fn names(word: &str, pinyin: &str) -> Option<Vec<String>> {
    let (bases, mut tones): (Vec<String>, Vec<Option<u8>>) = pinyin
        .split_whitespace()
        .map(|syllable| {
            let tone = syllable_tone(syllable)?;
            let base = &syllable[..syllable.len() - 1];
            Some((base.to_lowercase().replace("u:", "v"), Some(tone)))
        })
        .collect::<Option<_>>()?;
    // 瓩 is two syllables, and the mark in a foreign name is none.
    if word.chars().count() == tones.len() {
        let mut run = Run::default();
        run.push(word, tones);
        tones = run.spoken();
    }
    let named = bases.iter().zip(tones);
    named
        .map(|(base, tone)| Some(format!("{base}{}", tone?)))
        .collect()
}
