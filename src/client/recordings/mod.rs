//! What a word sounds like, from audio-cmn's recordings: its own recording
//! where the pack holds one, and otherwise the syllables it is read in,
//! joined. The pack is the stored zip `scripts/pack-recordings.sh` makes:
//! `hsk/cmn-<word>.mp3` by the word's Simplified form, and
//! `syllabs/cmn-<syllable><tone>.mp3`, all at one sample rate.

mod syllables;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use zip::ZipArchive;

use crate::client::cache::Clip;

/// Quieter than this is the silence a syllable's recording opens and ends
/// with, about -34 dB, which is cut before syllables are joined.
const SILENCE: f32 = 0.02;

/// What is kept of that silence either side of a syllable, in seconds, so
/// that its consonant is not clipped.
const MARGIN: f32 = 0.02;

/// audio-cmn's recordings, read from the pack as they are asked for.
pub struct Recordings {
    pack: ZipArchive<BufReader<File>>,
}

impl Recordings {
    /// Opens the pack at `path`, reading only its list of files, through a
    /// buffer: the list is ten thousand small records.
    ///
    /// # Errors
    ///
    /// The file cannot be opened or is not a zip, said with its path.
    pub fn open(path: &Path) -> Result<Self, String> {
        let opened = File::open(path).map_err(|why| why.to_string());
        let buffered = opened.map(BufReader::new);
        let pack = buffered.and_then(|file| ZipArchive::new(file).map_err(|why| why.to_string()));
        pack.map(|pack| Self { pack })
            .map_err(|why| format!("{}: {why}", path.display()))
    }

    /// What `word` sounds like: the recording of `simplified`, its
    /// Simplified form, or else the syllables of `pinyin`, CC-CEDICT's
    /// numbered reading of it, joined. `None` when the pack holds neither:
    /// no recording and no reading, or a syllable it has no recording of.
    pub fn said(&mut self, word: &str, simplified: &str, pinyin: Option<&str>) -> Option<Clip> {
        self.recorded(&format!("hsk/cmn-{simplified}.mp3"))
            .or_else(|| self.syllables(word, pinyin?))
    }

    fn syllables(&mut self, word: &str, pinyin: &str) -> Option<Clip> {
        let mut samples = Vec::new();
        let mut sample_rate = 0;
        for name in syllables::names(word, pinyin)? {
            let clip = self.recorded(&format!("syllabs/cmn-{name}.mp3"))?;
            samples.extend_from_slice(trimmed(&clip.samples, clip.sample_rate));
            sample_rate = clip.sample_rate;
        }
        (sample_rate > 0).then(|| Clip {
            samples,
            sample_rate,
            marks: Vec::new(),
        })
    }

    fn recorded(&mut self, name: &str) -> Option<Clip> {
        let mut entry = self.pack.by_name(name).ok()?;
        let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
        entry.read_to_end(&mut bytes).ok()?;
        decoded(bytes)
    }
}

/// An MP3's samples, its channels averaged to one.
fn decoded(bytes: Vec<u8>) -> Option<Clip> {
    let stream = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes)),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let probe = symphonia::default::get_probe();
    let mut format = probe
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let id = track.id;
    let parameters = track.codec_params.as_ref()?.audio()?;
    let codecs = symphonia::default::get_codecs();
    let mut decoder = codecs
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .ok()?;
    let mut samples = Vec::new();
    let mut sample_rate = 0;
    let mut frame = Vec::new();
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        sample_rate = audio.spec().rate();
        let channels = audio.spec().channels().count().max(1);
        frame.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut frame);
        let mono = frame.chunks(channels);
        samples.extend(mono.map(|all| all.iter().sum::<f32>() / channels as f32));
    }
    (sample_rate > 0).then(|| Clip {
        samples,
        sample_rate,
        marks: Vec::new(),
    })
}

/// `samples` without the silence either side, but for a margin of it.
fn trimmed(samples: &[f32], sample_rate: u32) -> &[f32] {
    let is_heard = |sample: &f32| sample.abs() > SILENCE;
    let (Some(first), Some(last)) = (
        samples.iter().position(is_heard),
        samples.iter().rposition(is_heard),
    ) else {
        return &[];
    };
    let margin = (MARGIN * sample_rate as f32) as usize;
    &samples[first.saturating_sub(margin)..(last + margin + 1).min(samples.len())]
}
