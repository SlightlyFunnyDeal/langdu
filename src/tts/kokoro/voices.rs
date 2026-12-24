//! The styles a checkpoint's speakers come with: for each speaker, a row
//! for every count of phonemes an utterance may have.

use crate::tts::Error;

/// Bytes in each number of a voices file.
const FLOAT: usize = size_of::<f32>();

/// Every speaker's styles.
#[derive(Debug)]
pub(super) struct Voices {
    /// `[speakers, rows, width]`, flat.
    styles: Vec<f32>,
    rows: usize,
    width: usize,
}

impl Voices {
    /// Reads a voices file: little-endian `f32`, `[speakers, rows, width]`.
    pub(super) fn read(voices: &[u8], rows: usize, width: usize) -> Result<Self, Error> {
        let speaker = rows * width * FLOAT;
        if speaker == 0 || voices.is_empty() || !voices.len().is_multiple_of(speaker) {
            return Err(Error::Inconsistent(format!(
                "voices of {} bytes, which is not speakers of {rows} styles of {width} numbers",
                voices.len()
            )));
        }
        let (floats, _) = voices.as_chunks::<FLOAT>();
        Ok(Self {
            styles: floats
                .iter()
                .map(|bytes| f32::from_le_bytes(*bytes))
                .collect(),
            rows,
            width,
        })
    }

    /// The longest utterance there is a style for, in phonemes.
    pub(super) const fn rows(&self) -> usize {
        self.rows
    }

    pub(super) const fn speakers(&self) -> usize {
        self.styles.len() / (self.rows * self.width)
    }

    /// The style `speaker` says an utterance of `phonemes` in, of which
    /// there are from one to [`rows`](Self::rows): the row for one fewer,
    /// as the checkpoint's own code reads it.
    pub(super) fn style(&self, speaker: usize, phonemes: usize) -> Result<&[f32], Error> {
        let speakers = self.speakers();
        if speaker >= speakers {
            return Err(Error::Request(format!(
                "speaker {speaker}, where the voice has {speakers} numbered from 0"
            )));
        }
        let row = speaker * self.rows + phonemes - 1;
        Ok(&self.styles[row * self.width..][..self.width])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: usize = 3;
    const WIDTH: usize = 2;

    /// Two speakers, each number the place it holds.
    fn voices() -> Voices {
        let bytes: Vec<u8> = (0..2 * ROWS * WIDTH)
            .flat_map(|at| (at as f32).to_le_bytes())
            .collect();
        Voices::read(&bytes, ROWS, WIDTH).expect("two speakers")
    }

    #[test]
    fn an_utterance_is_said_in_the_row_for_one_phoneme_fewer() {
        assert_eq!(voices().style(0, 1).expect("a speaker"), [0.0, 1.0]);
        assert_eq!(voices().style(1, 3).expect("a speaker"), [10.0, 11.0]);
    }

    #[test]
    fn a_speaker_past_the_last_is_refused() {
        assert_eq!(voices().speakers(), 2);
        assert!(matches!(voices().style(2, 1), Err(Error::Request(_))));
    }

    #[test]
    fn a_file_that_is_not_whole_speakers_is_an_error() {
        let short = [0; ROWS * WIDTH * FLOAT - 1];

        assert!(matches!(
            Voices::read(&short, ROWS, WIDTH),
            Err(Error::Inconsistent(_))
        ));
        assert!(Voices::read(&[], ROWS, WIDTH).is_err());
    }
}
