//! Who each voice reads as: every speaker a reader can be offered, how the
//! file and the command line spell each one, and how the model numbers it.

use crate::client::voice::VoiceKind;

/// How a speaker sounds, as the picker describes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    /// A woman's voice.
    Woman,
    /// A man's voice.
    Man,
}

/// What colours a speaker's Mandarin, where the model's own card says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    /// Beijing dialect.
    Beijing,
    /// Sichuan dialect.
    Sichuan,
    /// A native English speaker.
    English,
    /// A native Japanese speaker.
    Japanese,
    /// A native Korean speaker.
    Korean,
}

/// One speaker of one voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Speaker {
    /// What the settings file and `--speaker` call them.
    pub name: &'static str,
    /// How they sound.
    pub sex: Sex,
    /// What colours their Mandarin, if anything does.
    pub accent: Option<Accent>,
}

const fn speaker(name: &'static str, sex: Sex, accent: Option<Accent>) -> Speaker {
    Speaker { name, sex, accent }
}

/// Qwen3's speakers, women first, as the checkpoint's `spk_id` names them
/// and its model card describes them.
const QWEN3: [Speaker; 9] = [
    speaker("vivian", Sex::Woman, None),
    speaker("serena", Sex::Woman, None),
    speaker("ono_anna", Sex::Woman, Some(Accent::Japanese)),
    speaker("sohee", Sex::Woman, Some(Accent::Korean)),
    speaker("uncle_fu", Sex::Man, None),
    speaker("dylan", Sex::Man, Some(Accent::Beijing)),
    speaker("eric", Sex::Man, Some(Accent::Sichuan)),
    speaker("ryan", Sex::Man, Some(Accent::English)),
    speaker("aiden", Sex::Man, Some(Accent::English)),
];

/// `PrimeTTS`'s speakers, in the order the checkpoint numbers them.
const PRIMETTS: [Speaker; 3] = [
    speaker("xinran", Sex::Woman, None),
    speaker("anchen", Sex::Man, None),
    speaker("bowen", Sex::Man, None),
];

/// Kokoro's speakers in the order its voices file holds them, which is
/// the number it knows each by: three English voices, then every `zf_`,
/// then every `zm_`, as the pinned `model.onnx` lists them.
const KOKORO: [&str; 103] = [
    "af_maple", "af_sol", "bf_vale", "zf_001", "zf_002", "zf_003", "zf_004", "zf_005", "zf_006",
    "zf_007", "zf_008", "zf_017", "zf_018", "zf_019", "zf_021", "zf_022", "zf_023", "zf_024",
    "zf_026", "zf_027", "zf_028", "zf_032", "zf_036", "zf_038", "zf_039", "zf_040", "zf_042",
    "zf_043", "zf_044", "zf_046", "zf_047", "zf_048", "zf_049", "zf_051", "zf_059", "zf_060",
    "zf_067", "zf_070", "zf_071", "zf_072", "zf_073", "zf_074", "zf_075", "zf_076", "zf_077",
    "zf_078", "zf_079", "zf_083", "zf_084", "zf_085", "zf_086", "zf_087", "zf_088", "zf_090",
    "zf_092", "zf_093", "zf_094", "zf_099", "zm_009", "zm_010", "zm_011", "zm_012", "zm_013",
    "zm_014", "zm_015", "zm_016", "zm_020", "zm_025", "zm_029", "zm_030", "zm_031", "zm_033",
    "zm_034", "zm_035", "zm_037", "zm_041", "zm_045", "zm_050", "zm_052", "zm_053", "zm_054",
    "zm_055", "zm_056", "zm_057", "zm_058", "zm_061", "zm_062", "zm_063", "zm_064", "zm_065",
    "zm_066", "zm_068", "zm_069", "zm_080", "zm_081", "zm_082", "zm_089", "zm_091", "zm_095",
    "zm_096", "zm_097", "zm_098", "zm_100",
];

/// Where Kokoro's own Mandarin speakers begin in [`KOKORO`], after the
/// English ones.
const KOKORO_MANDARIN: usize = 3;

/// A Kokoro speaker, told apart by the prefix upstream names them with.
fn kokoro(name: &'static str) -> Speaker {
    let sex = if name.starts_with("zm_") {
        Sex::Man
    } else {
        Sex::Woman
    };
    let accent = (!name.starts_with('z')).then_some(Accent::English);
    speaker(name, sex, accent)
}

impl VoiceKind {
    /// Every speaker it can read as, in the order a reader is offered them:
    /// women before men, and Kokoro's English voices after its Mandarin
    /// ones.
    #[must_use]
    pub fn speakers(self) -> Vec<Speaker> {
        match self {
            Self::Qwen3 => QWEN3.to_vec(),
            Self::PrimeTts => PRIMETTS.to_vec(),
            Self::Kokoro => KOKORO[KOKORO_MANDARIN..]
                .iter()
                .chain(&KOKORO[..KOKORO_MANDARIN])
                .copied()
                .map(kokoro)
                .collect(),
        }
    }

    /// The number the model knows a speaker by, from how the file or the
    /// command line spells them: Kokoro's by name or by number, so a
    /// setting written before its names were offered still reads.
    #[must_use]
    pub fn speaker_number(self, spelled: &str) -> Option<usize> {
        match self {
            Self::Kokoro => spelled
                .parse()
                .ok()
                .or_else(|| KOKORO.iter().position(|name| *name == spelled)),
            Self::Qwen3 => QWEN3.iter().position(|known| known.name == spelled),
            Self::PrimeTts => PRIMETTS.iter().position(|known| known.name == spelled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speaker_is_offered_once_and_found_by_its_name() {
        for voice in VoiceKind::ALL {
            let speakers = voice.speakers();
            for (offered, speaker) in speakers.iter().enumerate() {
                assert!(
                    voice.speaker_number(speaker.name).is_some(),
                    "{voice:?} {}",
                    speaker.name
                );
                assert!(
                    !speakers[..offered].contains(speaker),
                    "{voice:?} offers {} twice",
                    speaker.name
                );
            }
        }
        let counts = VoiceKind::ALL.map(|voice| voice.speakers().len());
        assert_eq!(counts, [9, 103, 3]);
    }

    #[test]
    fn kokoro_reads_a_speaker_by_name_or_by_the_number_it_was_written_as() {
        let kokoro = VoiceKind::Kokoro;
        assert_eq!(kokoro.speaker_number("zf_001"), Some(3));
        assert_eq!(kokoro.speaker_number("3"), Some(3));
        assert_eq!(kokoro.speaker_number("zm_100"), Some(102));
        assert_eq!(kokoro.speaker_number("af_maple"), Some(0));
        assert_eq!(kokoro.speaker_number("vivian"), None);
    }

    #[test]
    fn kokoro_offers_women_then_men_then_its_english_voices() {
        let offered = VoiceKind::Kokoro.speakers();
        assert_eq!(offered[0].name, "zf_001");
        assert_eq!(offered[55].name, "zm_009");
        assert_eq!(offered[55].sex, Sex::Man);
        assert_eq!(offered[100].name, "af_maple");
        assert_eq!(offered[100].accent, Some(Accent::English));
    }

    #[test]
    fn the_default_speaker_of_each_voice_is_one_it_offers() {
        for voice in VoiceKind::ALL {
            assert!(voice.speaker_number(voice.default_speaker()).is_some());
        }
    }

    /// Bytes one Kokoro speaker's styles take in its voices file: 510
    /// lengths of a 256-wide style, as `f32`.
    const KOKORO_STYLE_BYTES: u64 = 510 * 256 * 4;

    fn model_file(voice: VoiceKind, name: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(voice.default_models())
            .join(name)
    }

    #[test]
    #[ignore = "needs every voice fetched"]
    fn each_catalogue_is_the_speakers_its_fetched_model_has() {
        let qwen3 = std::fs::read_to_string(model_file(VoiceKind::Qwen3, "config.json"))
            .expect("the qwen3 config");
        for speaker in QWEN3 {
            assert!(
                qwen3.contains(&format!("\"{}\"", speaker.name)),
                "{}",
                speaker.name
            );
        }
        let voices = std::fs::metadata(model_file(VoiceKind::Kokoro, "voices.bin"))
            .expect("kokoro's voices")
            .len();
        assert_eq!(voices / KOKORO_STYLE_BYTES, KOKORO.len() as u64);
        let prime = std::fs::read_to_string(model_file(VoiceKind::PrimeTts, "config.json"))
            .expect("the primetts config");
        assert!(prime.contains("\"n_speakers\": 3"), "{prime}");
    }
}
