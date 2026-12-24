//! The samples built in: [`SAMPLE`](super::SAMPLE) by each of Qwen3's
//! speakers, heard with nothing downloaded and while another voice reads.
//! `client::voice::bench::samples` writes them.

use crate::client::voice::VoiceKind;

impl VoiceKind {
    /// `speaker`'s sample built in, as
    /// [`opus::decode`](crate::common::clip::opus::decode) reads it; none for
    /// a voice other than Qwen3, or a speaker it does not have.
    #[must_use]
    pub fn built_in_sample(self, speaker: &str) -> Option<&'static [u8]> {
        macro_rules! clip {
            ($name:literal) => {
                include_bytes!(concat!("../../../assets/samples/qwen3/", $name, ".opus"))
            };
        }
        if self != Self::Qwen3 {
            return None;
        }
        Some(match speaker {
            "vivian" => clip!("vivian"),
            "serena" => clip!("serena"),
            "ono_anna" => clip!("ono_anna"),
            "sohee" => clip!("sohee"),
            "uncle_fu" => clip!("uncle_fu"),
            "dylan" => clip!("dylan"),
            "eric" => clip!("eric"),
            "ryan" => clip!("ryan"),
            "aiden" => clip!("aiden"),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::client::voice::VoiceKind;
    use crate::common::clip::opus;

    /// Every speaker of Qwen3's has a clip that reads back as a sentence's
    /// length of speech, and no other voice's speaker has one.
    #[test]
    fn every_qwen3_speaker_has_a_clip_that_plays() {
        for voice in VoiceKind::ALL {
            for speaker in voice.speakers() {
                let clip = voice.built_in_sample(speaker.name);
                assert_eq!(clip.is_some(), voice == VoiceKind::Qwen3, "{speaker:?}");
                let Some(clip) = clip else { continue };
                let spoken = opus::decode(clip.to_vec()).expect("it decodes");
                let seconds = spoken.lasting().as_secs_f64();
                assert!((1.0..10.0).contains(&seconds), "{speaker:?}: {seconds}s");
            }
        }
    }
}
