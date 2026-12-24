//! What a session is read aloud with: the voice the command line chose,
//! where it is read from and who speaks it, and the name a clip is kept
//! under - settled one way for every frontend, so that the reader and an
//! export keep their clips under the same key.

use std::path::{Path, PathBuf};

use crate::epub::Narrator;
use rust_i18n::t;

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::paths::as_written;
use crate::client::voice::{Checkpoints, VoiceKind};

/// What the command line says of the voice and the translator.
#[derive(Debug, Clone)]
pub struct VoiceSettings {
    /// Which voice reads aloud.
    pub voice: VoiceKind,
    /// Where the voice is read from, or where the fetch leaves it.
    pub models: Option<PathBuf>,
    /// Which of the voice's speakers reads, or its own default.
    pub speaker: Option<String>,
    /// Where the translator is read from, there or not.
    pub translator: PathBuf,
    /// Whether burn runs on the CPU rather than the GPU.
    pub cpu: bool,
    /// Sentences the Qwen3 voice synthesizes in one pass, or its default.
    pub batch: Option<u16>,
}

/// What reads aloud: the voice named, from where it was named or where the
/// fetch leaves it, read by the speaker named or its own default.
///
/// # Errors
///
/// `--batch` was given for a voice that reads one sentence at a time.
pub fn checkpoints(settings: &VoiceSettings) -> Result<Checkpoints, String> {
    let voice = settings.voice;
    if voice.reads_one_at_a_time() && settings.batch.is_some() {
        return Err(batch_refused());
    }
    Ok(Checkpoints {
        voice,
        models: settings
            .models
            .clone()
            .unwrap_or_else(|| voice.fetched_models()),
        speaker: voice
            .speaker_or_default(settings.speaker.as_deref())
            .to_owned(),
        translator: Some(settings.translator.clone()),
    })
}

/// What `--batch` beside a voice that has no batches is refused with.
fn batch_refused() -> String {
    t!("cli.batch-refused").into_owned()
}

/// Who reads a book aloud: the speaker and the checkpoint, which are what
/// a sentence sounds like - and what an export records.
#[must_use]
pub fn narrator(checkpoints: &Checkpoints) -> Narrator {
    Narrator {
        speaker: checkpoints.speaker.clone(),
        checkpoint: as_written(&checkpoints.models).display().to_string(),
    }
}

/// Both caches, under `dir` when there is one: the clips keyed by who
/// reads them, so a clip is that narrator's alone, and the English by the
/// translator as it was named.
///
/// A voice whose readings are corrected keeps its clips under which
/// reading they are of as well, so a correction is heard rather than
/// played over by the clip from before it. That is this session's
/// business and not the narrator's: a book carries its own clips.
#[must_use]
pub fn caches(
    dir: Option<PathBuf>,
    kind: VoiceKind,
    narrator: &Narrator,
    translator: &Path,
) -> (ClipCache, TranslationCache) {
    (
        ClipCache::on_disk(dir.clone(), voice_key(kind, narrator)),
        TranslationCache::on_disk(dir, as_written(translator).display().to_string()),
    )
}

/// What a clip by `narrator` is kept under, which is everything besides
/// its words that decides what it sounds like.
///
/// Kokoro's speaker by the number its voices file knows them by, so a
/// setting written as `3` and one written as `zf_001` find the same clips.
#[must_use]
pub fn voice_key(kind: VoiceKind, narrator: &Narrator) -> String {
    let speaker = match kind {
        VoiceKind::Kokoro => kind
            .speaker_number(&narrator.speaker)
            .map_or_else(|| narrator.speaker.clone(), |number| number.to_string()),
        VoiceKind::Qwen3 | VoiceKind::PrimeTts => narrator.speaker.clone(),
    };
    let voice = crate::common::naming::voice_name(&speaker, &narrator.checkpoint);
    match kind.readings() {
        Some(readings) => format!("{voice}\0{readings}"),
        None => voice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::paths::data_dir;

    fn voiced(voice: VoiceKind) -> VoiceSettings {
        VoiceSettings {
            voice,
            models: None,
            speaker: None,
            translator: PathBuf::from(crate::client::paths::DEFAULT_TRANSLATOR),
            cpu: false,
            batch: None,
        }
    }

    /// A voice named and nothing else is found where the fetch leaves it,
    /// in the data directory, and read by its own default speaker.
    #[test]
    fn each_voice_has_its_own_directory_and_speaker() {
        let qwen3 = checkpoints(&voiced(VoiceKind::Qwen3)).expect("the Qwen3 voice");
        assert_eq!(qwen3.voice, VoiceKind::Qwen3);
        assert_eq!(qwen3.models, data_dir().join("models/qwen3-tts-0.6b"));
        assert_eq!(qwen3.speaker, crate::common::voice::DEFAULT_SPEAKER);

        let kokoro = checkpoints(&voiced(VoiceKind::Kokoro)).expect("kokoro");
        assert_eq!(kokoro.models, data_dir().join("models/kokoro-v1_1-zh"));
        assert_eq!(kokoro.speaker, "zf_001");

        let named = checkpoints(&VoiceSettings {
            models: Some(PathBuf::from("/m")),
            speaker: Some("0".to_owned()),
            ..voiced(VoiceKind::Kokoro)
        })
        .expect("kokoro, named");
        assert_eq!(named.models, PathBuf::from("/m"));
        assert_eq!(named.speaker, "0");
    }

    #[test]
    fn a_batch_is_refused_only_beside_a_voice_with_none() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let batched = |voice| VoiceSettings {
            batch: Some(4),
            ..voiced(voice)
        };
        assert!(checkpoints(&batched(VoiceKind::Qwen3)).is_ok());
        assert_eq!(
            checkpoints(&batched(VoiceKind::Kokoro)).err().as_deref(),
            Some(batch_refused().as_str())
        );
    }

    /// The reader and an export name a clip the same way, or an export
    /// would find none of what the reader spoke.
    #[test]
    fn a_clip_is_keyed_by_the_speaker_and_the_checkpoint() {
        let dir = crate::client::fixtures::temp_dir("session-key");
        let chosen = checkpoints(&voiced(VoiceKind::Kokoro)).expect("kokoro");
        let narrator = narrator(&chosen);
        assert_eq!(narrator.speaker, "zf_001");
        let kokoro = VoiceKind::Kokoro;
        let (mut clips, _) = caches(
            Some(dir.clone()),
            kokoro,
            &narrator,
            Path::new("translator"),
        );
        clips.insert(
            "你好。".to_owned(),
            crate::client::fixtures::fixture_spoken(&[0.25]),
        );

        let named = crate::common::naming::voice_name("3", "models/kokoro-v1_1-zh");
        let keyed = format!("{named}\0{}", crate::tts::Kokoro::READINGS);
        assert!(ClipCache::on_disk(Some(dir.clone()), keyed).holds("你好。"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A Kokoro speaker written by number before names were offered keeps
    /// the clips it already made.
    #[test]
    fn kokoro_by_number_and_by_name_keep_one_set_of_clips() {
        let by = |speaker: &str| Narrator {
            speaker: speaker.to_owned(),
            checkpoint: "models/kokoro-v1_1-zh".to_owned(),
        };
        let kokoro = VoiceKind::Kokoro;
        assert_eq!(
            voice_key(kokoro, &by("3")),
            voice_key(kokoro, &by("zf_001"))
        );
        assert_ne!(
            voice_key(kokoro, &by("4")),
            voice_key(kokoro, &by("zf_001"))
        );
        assert_ne!(
            voice_key(VoiceKind::PrimeTts, &by("xinran")),
            voice_key(VoiceKind::Qwen3, &by("xinran"))
        );
    }

    /// A voice where the fetch left it is keyed by the folder's name in the
    /// data directory, not where that is, so its clips and an exported book
    /// keep matching; a translator given in full is keyed by itself.
    #[test]
    fn a_voice_in_the_data_directory_is_keyed_as_it_is_written() {
        let kokoro = checkpoints(&voiced(VoiceKind::Kokoro)).expect("kokoro");
        assert_eq!(narrator(&kokoro).checkpoint, "models/kokoro-v1_1-zh");

        let elsewhere = Path::new("/elsewhere/qwen3-0.6b");
        let (_, translations) = caches(None, VoiceKind::Kokoro, &narrator(&kokoro), elsewhere);
        assert_eq!(translations.keyed_by(), "/elsewhere/qwen3-0.6b");
    }

    /// A voice whose readings are corrected keeps a clip under the reading
    /// it is of, so the same sentence by the same narrator is not found
    /// under the name another voice would give it.
    #[test]
    fn a_clip_of_a_voice_with_readings_is_keyed_by_them_too() {
        let chosen = checkpoints(&voiced(VoiceKind::PrimeTts)).expect("primetts");
        assert_eq!(chosen.models, data_dir().join("models/primetts-v2_1"));
        assert_eq!(chosen.speaker, "xinran");
        let narrator = narrator(&chosen);
        let translator = Path::new("translator");
        let (mut clips, _) = caches(None, VoiceKind::PrimeTts, &narrator, translator);
        clips.insert(
            "你好。".to_owned(),
            crate::client::fixtures::fixture_spoken(&[0.25]),
        );

        let named = clips.locate("你好。").expect("it is held").name;
        let (mut plain, _) = caches(None, VoiceKind::Qwen3, &narrator, translator);
        plain.insert(
            "你好。".to_owned(),
            crate::client::fixtures::fixture_spoken(&[0.25]),
        );
        assert_ne!(plain.locate("你好。").expect("it is held").name, named);
    }
}
