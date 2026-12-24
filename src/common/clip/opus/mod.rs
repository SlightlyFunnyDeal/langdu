//! The codec a clip is kept in, as one Ogg Opus stream per sentence.
//!
//! A novel is eighteen hours of speech, which is 3.2GB of what a voice
//! hands over and a quarter of a gigabyte of this - and Opus in Ogg is a
//! core EPUB audio type where a WAV is not, so a book saved with its
//! audio is a file another reader is obliged to open. Encoding once,
//! where a sentence is made, is what leaves everything after it a copy:
//! the cache writes bytes, the export streams them, and an import puts
//! them down as they arrived.
//!
//! Nothing here names a file or a thread: bytes and samples.

mod stream;

use std::time::Duration;

use opus_rs::{Application, OpusDecoder, OpusEncoder};

use crate::common::clip::opus::stream::{last_granule, opened, streamed};
use crate::common::clip::{Mark, SCALE, Spoken, scaled};

pub use crate::common::clip::opus::stream::PAGE;

/// What a clip is encoded at: the rate a voice makes it at, taken as it is.
///
/// Fed this, opus-rs 0.1.42 matches the reference implementation to within
/// a twentieth of a decibel at the same bitrate, measured on speech and on
/// a swept tone, so nothing is gained by raising it first.
const ENCODE_RATE: u32 = 24_000;

/// What every position in a stream is counted at, whatever the rate it
/// was encoded at.
const STREAM_RATE: u32 = 48_000;

/// Bits a second. Opus's own recommendation for wideband speech, and a
/// step above what a novel's size alone would ask for, a synthetic voice
/// having no fidelity to spare.
const BITRATE: i32 = 32_000;

/// How much of a clip one packet carries, in milliseconds.
const FRAME_MS: usize = 20;

/// Positions one packet carries at [`STREAM_RATE`].
const FRAME: usize = STREAM_RATE as usize * FRAME_MS / 1000;

/// Samples one packet is encoded from at [`ENCODE_RATE`].
const FED: usize = ENCODE_RATE as usize * FRAME_MS / 1000;

/// What the encoder draws on before the first sample it is given, in
/// [`STREAM_RATE`] positions, which every reader trims before playing.
///
/// The library states it nowhere and offers no way to ask, so this is what
/// the reference implementation reports for this rate; a swept tone
/// encoded here and decoded with nothing trimmed comes back within two
/// positions of it, and the test that a clip decodes back in step with
/// what it was made from is what holds it.
const PRE_SKIP: u16 = 312;

/// The largest packet Opus defines, so an encode never has to grow.
const MAX_PACKET: usize = 1276;

/// The longest frame it defines, which is what a packet may decode to.
const LONGEST_FRAME: usize = STREAM_RATE as usize * 120 / 1000;

/// Mono, this being one voice reading.
const CHANNELS: u8 = 1;

/// What a clip is, for whatever carries one somewhere it has to be
/// named. One of the three audio types EPUB calls core, which is what
/// makes a book written with these one every reader is obliged to play.
pub const MEDIA_TYPE: &str = "audio/ogg; codecs=opus";

/// Whether a voice speaking at `sample_rate` is one this can keep.
///
/// Asked where a voice is loaded rather than of every sentence it says,
/// so that a checkpoint this could not store is a voice that fails to
/// load with a reason rather than one that speaks and is never kept.
#[must_use]
pub const fn encodes(sample_rate: u32) -> bool {
    sample_rate == ENCODE_RATE
}

/// Encodes what a voice made, as the bytes of an Ogg Opus file that also
/// says where in its sentence the voice was, if `marks` does.
///
/// `None` for a rate [`encodes`] refuses, and for an encoder that will
/// not take the samples.
#[must_use]
pub fn encode(samples: &[i16], sample_rate: u32, marks: &[Mark]) -> Option<Vec<u8>> {
    if !encodes(sample_rate) {
        return None;
    }
    let spans = samples.len() * (STREAM_RATE / ENCODE_RATE) as usize;
    let frames = frames_for(spans);
    let fed: Vec<f32> = samples
        .iter()
        .map(|sample| f32::from(*sample) / SCALE)
        .chain(std::iter::repeat(0.0))
        .take(frames * FED)
        .collect();

    let mut encoder = OpusEncoder::new(ENCODE_RATE as i32, 1, Application::Voip).ok()?;
    encoder.bitrate_bps = BITRATE;
    let mut packets = Vec::with_capacity(frames);
    let mut packet = vec![0; MAX_PACKET];
    for frame in fed.chunks(FED) {
        let wrote = encoder.encode(frame, FED, &mut packet).ok()?;
        packets.push(packet[..wrote].to_vec());
    }
    Some(streamed(packets, spans, sample_rate, marks))
}

/// Reads a clip back, answering `None` for anything that is not one of
/// ours: bytes that are not an Opus stream, one that is not mono, or a
/// packet the decoder refuses.
///
/// What comes back is the samples that went in - the encoder's own
/// lead-in trimmed by what the stream says it is, and the padding its
/// last frame was filled out with trimmed by where the stream says it
/// ends. The bytes are kept beside them rather than dropped, since what
/// the cache hands an export is the file it read rather than a re-encode.
#[must_use]
pub fn decode(bytes: Vec<u8>) -> Option<Spoken> {
    let (head, mut packets) = opened(&bytes)?;
    let rate = head.rate;
    let lead = at_rate(u64::from(head.pre_skip), rate);
    let mut decoder = OpusDecoder::new(rate as i32, 1).ok()?;
    let mut frame = vec![0.0; LONGEST_FRAME];
    let mut samples = Vec::with_capacity(at_rate(last_granule(&bytes)?, rate));
    let mut skipped = 0;
    let mut last = 0;

    while let Some(packet) = packets.read_packet().ok()? {
        let filled = decoder
            .decode(&packet.data, LONGEST_FRAME, &mut frame)
            .ok()?;
        // The lead-in is passed over as it arrives rather than removed
        // afterwards, which would shift every sample that followed it.
        let taken = (lead - skipped).min(filled);
        skipped += taken;
        samples.extend(frame[taken..filled].iter().map(|sample| scaled(*sample)));
        last = packet.absgp_page();
    }
    if skipped < lead {
        return None;
    }
    samples.truncate(at_rate(last.saturating_sub(u64::from(head.pre_skip)), rate));
    Some(Spoken::kept(samples, rate, bytes, head.marks))
}

/// Whether these bytes are a clip this can give back.
///
/// The header and one packet, not the whole of it: a file that breaks
/// later is forgotten where it is read and the sentence goes back to
/// being unspoken, which is the answer a half-read clip wants anyway.
#[must_use]
pub fn is_clip(bytes: &[u8]) -> bool {
    let Some((head, mut packets)) = opened(bytes) else {
        return false;
    };
    let (Ok(Some(audio)), Ok(mut decoder)) =
        (packets.read_packet(), OpusDecoder::new(head.rate as i32, 1))
    else {
        return false;
    };
    let mut frame = vec![0.0; LONGEST_FRAME];
    decoder
        .decode(&audio.data, LONGEST_FRAME, &mut frame)
        .is_ok()
}

/// How long a clip sounds for, from its first page and its last.
///
/// An export asks this of every sentence in a book, so what it must not
/// do is decode one: where a stream ends is written in its final page,
/// which is why the caller is asked for the two ends rather than the
/// file. They may be the same bytes, and for a clip smaller than a page
/// they always are.
#[must_use]
pub fn duration_of(head: &[u8], tail: &[u8]) -> Option<Duration> {
    let (head, _) = opened(head)?;
    let spans = last_granule(tail)?.saturating_sub(u64::from(head.pre_skip));
    Some(Duration::from_secs_f64(
        spans as f64 / f64::from(STREAM_RATE),
    ))
}

/// A count of [`STREAM_RATE`] positions in the rate a clip was made at.
///
/// A stream states every position it has in that one rate however it was
/// made, which is the only place the two are allowed to be confused.
const fn at_rate(counted: u64, rate: u32) -> usize {
    (counted * rate as u64 / STREAM_RATE as u64) as usize
}

/// How many frames a clip spanning `spans` positions is encoded as: enough
/// to cover the lead-in as well as the sound.
const fn frames_for(spans: usize) -> usize {
    (spans + PRE_SKIP as usize).div_ceil(FRAME)
}

#[cfg(test)]
mod tests {
    use super::{ENCODE_RATE, Mark, decode, duration_of, encode, is_clip};

    /// The rate a voice makes a clip at.
    const RATE: u32 = ENCODE_RATE;

    /// How far out a clip may come back and still be in step. A lossy
    /// codec does not return the samples it was given, so where they line
    /// up is measured rather than exact; a pre-skip wrong by even one
    /// frame would be a hundred and fifty times this.
    const IN_STEP: i64 = 8;

    /// A swept tone, which is what a mis-set filter or a mis-trimmed
    /// lead-in shows up in. Swept rather than held: a steady tone repeats
    /// itself, so it lines up against itself a whole period out and the
    /// measurement below would read that as being in step.
    fn spoken(samples: usize) -> Vec<i16> {
        let mut turned = 0.0;
        (0..samples)
            .map(|at| {
                turned += (200.0 + at as f32 / 8.0) / RATE as f32 * std::f32::consts::TAU;
                (turned.sin() * 8000.0) as i16
            })
            .collect()
    }

    /// Where one clip stands against another, and how far apart they are
    /// where they line up: an encode that lost its lead-in is a lag, and
    /// one that lost its sound is a poor ratio at lag zero.
    fn compared(made: &[i16], read: &[i16]) -> (i64, f64) {
        let reach = 400;
        let mut best = (0, f64::MIN);
        for lag in -reach..reach {
            let matched: f64 = made
                .iter()
                .enumerate()
                .filter_map(|(at, sample)| {
                    let against = read.get(usize::try_from(at as i64 + lag).ok()?)?;
                    Some(f64::from(*sample) * f64::from(*against))
                })
                .sum();
            if matched > best.1 {
                best = (lag, matched);
            }
        }
        let (mut sound, mut apart) = (0.0, 0.0);
        for (at, sample) in made.iter().enumerate() {
            let Some(against) = usize::try_from(at as i64 + best.0)
                .ok()
                .and_then(|at| read.get(at))
            else {
                continue;
            };
            sound += f64::from(*sample).powi(2);
            apart += (f64::from(*sample) - f64::from(*against)).powi(2);
        }
        (best.0, 10.0 * (sound / apart).log10())
    }

    /// The whole claim: what a voice made is what comes back, sample for
    /// sample and in step with itself. The lead-in the encoder draws on
    /// before the first sample is what a wrong pre-skip moves, and the
    /// last frame's padding is what a wrong final page leaves on the end.
    #[test]
    fn a_clip_comes_back_the_length_it_went_in() {
        // A clip filling its last frame exactly is the one that would
        // otherwise come back short, the lead-in wanting frames of its own.
        for samples in [1, 479, 480, 2400, 24_000, 24_001] {
            let made = spoken(samples);

            let bytes = encode(&made, RATE, &[]).expect("it encodes");
            let read = decode(bytes).expect("it decodes");

            assert_eq!(read.sample_rate, RATE);
            assert_eq!(
                read.samples.len(),
                made.len(),
                "a clip of {samples} lost the lead-in or kept the padding"
            );
        }
    }

    #[test]
    fn a_clip_comes_back_in_step_with_what_it_was_made_from() {
        let made = spoken(24_000);

        let read = decode(encode(&made, RATE, &[]).expect("it encodes")).expect("it decodes");
        let (lag, apart) = compared(&made, &read.samples);

        assert!(
            lag.abs() <= IN_STEP,
            "the pre-skip states what the encoder drew on, and this is {lag} out"
        );
        assert!(apart > 10.0, "and what comes back is the sound, not noise");
    }

    /// What the export asks of every sentence in a book, which is why it
    /// is answered from the two ends rather than by decoding.
    #[test]
    fn how_long_a_clip_lasts_is_read_from_its_ends() {
        let made = spoken(RATE as usize * 3 / 2);

        let bytes = encode(&made, RATE, &[]).expect("it encodes");
        let lasting = duration_of(&bytes, &bytes).expect("its ends are there");

        assert_eq!(lasting, std::time::Duration::from_secs_f64(1.5));
    }

    #[test]
    fn a_clip_is_smaller_than_the_samples_it_was_made_from() {
        let made = spoken(RATE as usize * 5);

        let bytes = encode(&made, RATE, &[]).expect("it encodes");

        assert!(
            bytes.len() * 8 < made.len() * 2,
            "eight times smaller at least, or the bitrate is not what it says"
        );
    }

    #[test]
    fn a_clip_made_with_marks_reads_back_with_them_and_one_without_has_none() {
        let marks = [(6, 480), (9, 1_020), (12, 1_500)].map(|(byte, millis)| Mark { byte, millis });
        let samples = spoken(RATE as usize);

        let timed = decode(encode(&samples, RATE, &marks).expect("it encodes")).expect("a clip");
        let plain = decode(encode(&samples, RATE, &[]).expect("it encodes")).expect("a clip");

        assert_eq!(timed.marks(), marks);
        assert_eq!(timed.samples().len(), samples.len());
        assert_eq!(plain.marks(), []);
    }

    #[test]
    fn a_rate_this_does_not_encode_is_refused() {
        assert!(encode(&spoken(480), 16_000, &[]).is_none());
    }

    /// What an import asks before it claims a sentence.
    #[test]
    fn a_clip_is_told_from_what_is_not_one() {
        let bytes = encode(&spoken(4800), RATE, &[]).expect("it encodes");

        assert!(is_clip(&bytes));
        assert!(!is_clip(b"RIFF\0\0\0\0WAVEfmt "), "a WAV is not a clip");
        assert!(!is_clip(&[]), "and neither is nothing");
        assert!(!is_clip(&bytes[..bytes.len() / 2]), "nor half of one");
    }

    /// A clip opus-rs 0.1.32 encoded from `spoken(KEPT_SPANS)`, and the
    /// samples 0.1.42 decodes it to, as sixteen-bit little-endian.
    const KEPT: &[u8] = include_bytes!("../../../../tests/fixtures/clip-opus-rs-0.1.32.opus");
    const KEPT_READ: &[u8] =
        include_bytes!("../../../../tests/fixtures/clip-opus-rs-0.1.32-read-by-0.1.42.pcm");
    const KEPT_SPANS: usize = 7200;

    /// A clip outlives the session that wrote it, so one an earlier codec
    /// kept reads whole, in step, and to the very samples the pinned codec
    /// was last checked to read it to against libopus. A new pin that moves
    /// a sample fails here, to be checked against libopus again.
    #[test]
    fn a_clip_an_earlier_codec_kept_reads_as_the_checked_codec_read_it() {
        let made = spoken(KEPT_SPANS);
        let checked: Vec<i16> = KEPT_READ
            .as_chunks()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect();

        let read = decode(KEPT.to_vec()).expect("it decodes");
        let (lag, _) = compared(&made, &read.samples);
        let moved = read
            .samples
            .iter()
            .zip(&checked)
            .position(|(now, then)| now != then);

        assert_eq!(read.sample_rate, RATE);
        assert_eq!(read.samples.len(), made.len());
        assert_eq!(checked.len(), made.len());
        assert!(lag.abs() <= IN_STEP, "a kept clip reads {lag} out of step");
        assert_eq!(moved, None, "a kept clip reads unlike it was checked to");
    }

    #[test]
    fn bytes_that_are_not_a_clip_do_not_decode() {
        assert!(decode(b"OggS not really".to_vec()).is_none());
        assert!(decode(Vec::new()).is_none());
    }

    /// Writes one out, since matching a waveform and sounding like speech
    /// are different claims and only an ear settles the second.
    ///
    /// `LANGDU_CLIP` names a WAV to encode - a sentence an earlier
    /// session spoke, which is the only thing that answers whether this
    /// sounds like the voice. Without one it is the swept tone above,
    /// which answers only that a file plays.
    #[test]
    #[ignore = "writes target/opus.opus for listening"]
    fn one_clip_is_written_out_to_listen_to() {
        let made = match std::env::var_os("LANGDU_CLIP") {
            Some(at) => {
                let mut read = hound::WavReader::open(at).expect("a readable WAV");
                assert_eq!(read.spec().sample_rate, RATE, "at the rate a voice speaks");
                read.samples::<i16>()
                    .map(|sample| sample.expect("a sample"))
                    .collect()
            }
            None => spoken(RATE as usize * 2),
        };

        let bytes = encode(&made, RATE, &[]).expect("it encodes");
        std::fs::write("target/opus.opus", &bytes).expect("it writes");

        println!(
            "{} samples, {} bytes as sixteen-bit samples, {} bytes as this: {:.1}x",
            made.len(),
            made.len() * 2,
            bytes.len(),
            made.len() as f64 * 2.0 / bytes.len() as f64
        );
    }
}
