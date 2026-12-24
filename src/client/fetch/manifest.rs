//! What `langdu fetch` downloads, from where, and where it leaves it - in
//! the data directory, under the directories the reader's default paths
//! name.
//!
//! Every Hugging Face file names the commit it was read at rather than
//! `main`: a download is resumed, and a file replaced upstream between two
//! runs would otherwise be the head of one revision and the tail of another.
//! Each is pinned by its SHA-256 too, which a file already there is checked
//! against on every fetch: a pin moved to a new commit replaces it. Kokoro's
//! and `PrimeTTS`'s checkpoints are checked as they download, and kept only as
//! the safetensors they are rewritten to, which are not checked again.

use std::path::{Path, PathBuf};

use crate::client::paths::DEFAULT_TRANSLATOR;
use crate::client::voice::VoiceKind;

mod dictionaries;

pub use dictionaries::{
    CNOTES, DHARMARAKSA, DINGFUBAO, FGS_GLOSSARY, GUANGYUN, HUILIN, KANGXI, MOE_CONCISED,
    MOE_HAKKA_DAPU, MOE_HAKKA_HAILU, MOE_HAKKA_NANSIXIAN, MOE_HAKKA_RAOPING, MOE_HAKKA_SIXIAN,
    MOE_HAKKA_ZHAOAN, MOE_IDIOMS, MOE_REVISED, MOE_TAIGI, NANSHAN, NTI_NAMES, NTI_TERMS, SOOTHILL,
    YUPIAN,
};

/// One file of a model, fetched as it is published.
#[derive(Debug, Clone, Copy)]
pub struct File {
    /// Where it is published.
    pub url: &'static str,
    /// The directory it is kept in.
    pub dir: &'static str,
    /// What it is called there.
    pub name: &'static str,
    /// How long it is as published. One written again in place is now some
    /// other length, so this is only near it.
    pub bytes: u64,
    /// The SHA-256 its bytes must have, in lowercase hex; none where no
    /// checksum can hold: a file its publisher writes again each night, or
    /// one not yet published.
    pub sha256: Option<&'static str>,
}

impl File {
    /// Where it is kept under `root`.
    pub fn under(&self, root: &Path) -> PathBuf {
        root.join(self.dir).join(self.name)
    }
}

// One macro a repository, so its commit is written once and no two of its
// files can come to name different ones.
macro_rules! qwen3_tts {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice/resolve/85e237c12c027371202489a0ec509ded67b5e4b5/",
            $file
        )
    };
}
macro_rules! qwen2_5 {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Qwen/Qwen2.5-0.5B/resolve/060db6499f32faf8b98477b0a26969ef7d8b9987/",
            $file
        )
    };
}
macro_rules! qwen3_0_6b {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Qwen/Qwen3-0.6B/resolve/c1899de289a04d12100db370d81485cdf75e47ca/",
            $file
        )
    };
}
macro_rules! qwen3_1_7b {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Qwen/Qwen3-1.7B/resolve/70d244cc86ccca08cf5af4e1e306ecf908b1ad5e/",
            $file
        )
    };
}
macro_rules! kokoro {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/hexgrad/Kokoro-82M-v1.1-zh/resolve/01e7505bd6a7a2ac4975463114c3a7650a9f7218/",
            $file
        )
    };
}
macro_rules! kokoro_lexicons {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/kokoro-multi-lang-v1_1/resolve/423bfb9ccd6a66115a76602a9630ffea265ae176/",
            $file
        )
    };
}

const QWEN3: &str = VoiceKind::Qwen3.default_models();

pub const TRANSLATOR_1_7B_DIR: &str = "models/qwen3-1.7b";

/// Qwen3-TTS 0.6B `CustomVoice`: Mandarin, nine voices. It ships vocab.json
/// and merges.txt but no tokenizer.json; the Qwen2.5 one is what upstream
/// tooling substitutes. The weights come last, being what the voice is known
/// to be there by. Another checkpoint pinned here has the samples built in
/// written again, by `client::voice::bench::samples`.
pub const VOICE: [File; 5] = [
    File {
        url: qwen3_tts!("config.json"),
        dir: QWEN3,
        name: "config.json",
        bytes: 4908,
        sha256: Some("81aca2b6fac304944d8acf345272d8a9a727d5fc2e2e66b222ab4729340c7455"),
    },
    File {
        url: qwen3_tts!("speech_tokenizer/config.json"),
        dir: QWEN3,
        name: "speech_tokenizer/config.json",
        bytes: 2336,
        sha256: Some("ee65bb901c876664ab8707c487157aa1a6ee57c65969b28fb5ec9dc211e68167"),
    },
    File {
        url: qwen3_tts!("speech_tokenizer/model.safetensors"),
        dir: QWEN3,
        name: "speech_tokenizer/model.safetensors",
        bytes: 682_293_092,
        sha256: Some("836b7b357f5ea43e889936a3709af68dfe3751881acefe4ecf0dbd30ba571258"),
    },
    File {
        url: qwen2_5!("tokenizer.json"),
        dir: QWEN3,
        name: "tokenizer.json",
        bytes: 7_031_645,
        sha256: Some("c0382117ea329cdf097041132f6d735924b697924d6f6fc3945713e96ce87539"),
    },
    File {
        url: qwen3_tts!("model.safetensors"),
        dir: QWEN3,
        name: "model.safetensors",
        bytes: 1_811_626_576,
        sha256: Some("bc3c7e785eb961179c25450d1acff03f839e0002f2f3a5aeb67b5735c0fa2adb"),
    },
];

/// The translator: a Qwen3 text checkpoint, whose decoder is the talker's
/// own shape. `tokenizer_config.json` is read by nothing here; it states
/// the chat template the port writes out itself. `config.json` comes last,
/// being what a translator is known to be there by.
pub const TRANSLATOR: [File; 4] = [
    File {
        url: qwen3_0_6b!("tokenizer.json"),
        dir: DEFAULT_TRANSLATOR,
        name: "tokenizer.json",
        bytes: 11_422_654,
        sha256: Some("aeb13307a71acd8fe81861d94ad54ab689df773318809eed3cbe794b4492dae4"),
    },
    File {
        url: qwen3_0_6b!("tokenizer_config.json"),
        dir: DEFAULT_TRANSLATOR,
        name: "tokenizer_config.json",
        bytes: 9732,
        sha256: Some("d5d09f07b48c3086c508b30d1c9114bd1189145b74e982a265350c923acd8101"),
    },
    File {
        url: qwen3_0_6b!("model.safetensors"),
        dir: DEFAULT_TRANSLATOR,
        name: "model.safetensors",
        bytes: 1_503_300_328,
        sha256: Some("f47f71177f32bcd101b7573ec9171e6a57f4f4d31148d38e382306f42996874b"),
    },
    File {
        url: qwen3_0_6b!("config.json"),
        dir: DEFAULT_TRANSLATOR,
        name: "config.json",
        bytes: 726,
        sha256: Some("660db3b73d788119c04535e48cf9be5f55bc3100841a718637ae695b442f27dd"),
    },
];

/// The larger translator, in two shards and an index naming which tensor
/// is in which, `config.json` last as the other's is.
pub const TRANSLATOR_1_7B: [File; 6] = [
    File {
        url: qwen3_1_7b!("tokenizer.json"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "tokenizer.json",
        bytes: 11_422_654,
        sha256: Some("aeb13307a71acd8fe81861d94ad54ab689df773318809eed3cbe794b4492dae4"),
    },
    File {
        url: qwen3_1_7b!("tokenizer_config.json"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "tokenizer_config.json",
        bytes: 9732,
        sha256: Some("d5d09f07b48c3086c508b30d1c9114bd1189145b74e982a265350c923acd8101"),
    },
    File {
        url: qwen3_1_7b!("model.safetensors.index.json"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "model.safetensors.index.json",
        bytes: 25_605,
        sha256: Some("0d660e94b165eb912669a5249dff44b83188c4777a07ddb9611fb78d91b0578d"),
    },
    File {
        url: qwen3_1_7b!("model-00001-of-00002.safetensors"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "model-00001-of-00002.safetensors",
        bytes: 3_441_185_608,
        sha256: Some("169ad53ec313c3a34b06c0809216e4fc072cce444a5d4ff2b59690d064130ed5"),
    },
    File {
        url: qwen3_1_7b!("model-00002-of-00002.safetensors"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "model-00002-of-00002.safetensors",
        bytes: 622_329_984,
        sha256: Some("912becff8d60672aa8628ef08c05898d9adf17c2ad4ae3caf99b065622fdeff9"),
    },
    File {
        url: qwen3_1_7b!("config.json"),
        dir: TRANSLATOR_1_7B_DIR,
        name: "config.json",
        bytes: 726,
        sha256: Some("1ddb5b89ebc90dcb417a45c213d818577e65976454d29385c8f6140771d95197"),
    },
];

macro_rules! primetts {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/Luigi/PrimeTTS/resolve/7c47a46121d7006b2fc3cf7c49349fe5a86a9c5d/",
            $file
        )
    };
}
macro_rules! primetts_lexicons {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/PrismLive/PrismVoice-TW/resolve/f2ce751a6bd50794c7df4c29d3a49cec4b781b9c/",
            $file
        )
    };
}

/// Where the Kokoro the library reads is kept.
pub const KOKORO_FILES_DIR: &str = VoiceKind::Kokoro.default_models();
/// And `PrimeTTS`.
pub const PRIMETTS_FILES_DIR: &str = VoiceKind::PrimeTts.default_models();

/// Kokoro v1.1-zh as its authors publish it, and what sherpa-onnx's
/// repackaging adds for reading a text: every speaker's styles in one
/// file, the lexicons, and the date and number rules.
pub const KOKORO_FILES: [File; 6] = [
    File {
        url: kokoro!("config.json"),
        dir: KOKORO_FILES_DIR,
        name: "config.json",
        bytes: 3228,
        sha256: Some("bc333efa5ce4ceff433c8c8e5d027a1eca0166001e4e4a62bea2d26ff7a46890"),
    },
    File {
        url: kokoro_lexicons!("voices.bin"),
        dir: KOKORO_FILES_DIR,
        name: "voices.bin",
        bytes: 53_790_720,
        sha256: Some("e64a5a581d8c2a350d848f51c3121657cd83aa07ed6109172177345874a7244c"),
    },
    File {
        url: kokoro_lexicons!("lexicon-us-en.txt"),
        dir: KOKORO_FILES_DIR,
        name: "lexicon-us-en.txt",
        bytes: 5_956_885,
        sha256: Some("7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14"),
    },
    File {
        url: kokoro_lexicons!("lexicon-zh.txt"),
        dir: KOKORO_FILES_DIR,
        name: "lexicon-zh.txt",
        bytes: 2_120_131,
        sha256: Some("fea060803db3e59193987f1a3436f56917bda09f3b3595b6588e46ae60cebf93"),
    },
    File {
        url: kokoro_lexicons!("date-zh.fst"),
        dir: KOKORO_FILES_DIR,
        name: "date-zh.fst",
        bytes: 59_154,
        sha256: Some("eb8aa079ae3cb81d8f4404992f39d61a0cb990947512b5b8d1e54d1f6980e718"),
    },
    File {
        url: kokoro_lexicons!("number-zh.fst"),
        dir: KOKORO_FILES_DIR,
        name: "number-zh.fst",
        bytes: 64_482,
        sha256: Some("743f402181fcfebf76cc2f0546b71fa26476e626fbe4e460fb7b4c3a7a8bd5bd"),
    },
];

/// Kokoro's weights as published, a `PyTorch` checkpoint, which is kept
/// only until it has been rewritten as [`crate::client::voice::KOKORO_WEIGHTS`].
pub const KOKORO_CHECKPOINT: File = File {
    url: kokoro!("kokoro-v1_1-zh.pth"),
    dir: KOKORO_FILES_DIR,
    name: "kokoro-v1_1-zh.pth",
    bytes: 327_247_856,
    sha256: Some("b1d8410fa44dfb5c15471fd6c4225ea6b4e9ac7fa03c98e8bea47a9928476e2b"),
};

/// What `PrimeTTS` v2.1 is read with: its authors' configuration and
/// symbols, a lexicon of Taiwan readings and an English one from a
/// repackaging of it, and the rules Kokoro writes digits out by.
pub const PRIMETTS_FILES: [File; 6] = [
    File {
        url: primetts!("configs/zhtw_mb_istft_16k_v21b.json"),
        dir: PRIMETTS_FILES_DIR,
        name: "config.json",
        bytes: 2075,
        sha256: Some("2aac470616634f18b047e3675f0dc6183d77a9b4ee77ed2c4e40a610a10157f9"),
    },
    File {
        url: primetts!("symbol_table.json"),
        dir: PRIMETTS_FILES_DIR,
        name: "symbol_table.json",
        bytes: 1890,
        sha256: Some("69f93040ce6aba6f798fc07a48b87c37de3c77924a2e7cb0cb795ef19251b315"),
    },
    File {
        url: primetts_lexicons!("lexicon.json"),
        dir: PRIMETTS_FILES_DIR,
        name: "lexicon.json",
        bytes: 7_478_790,
        sha256: Some("0b70bde59e385b0387d733fdc095424962171eb6c24ec3197f038a3eda077a6d"),
    },
    File {
        url: primetts_lexicons!("cmudict.dict"),
        dir: PRIMETTS_FILES_DIR,
        name: "cmudict.dict",
        bytes: 3_618_488,
        sha256: Some("81917843c7f44ce2b094ac63873c2c7a4cf802040792c455ba3ca406891c3d22"),
    },
    File {
        url: kokoro_lexicons!("date-zh.fst"),
        dir: PRIMETTS_FILES_DIR,
        name: "date-zh.fst",
        bytes: 59_154,
        sha256: Some("eb8aa079ae3cb81d8f4404992f39d61a0cb990947512b5b8d1e54d1f6980e718"),
    },
    File {
        url: kokoro_lexicons!("number-zh.fst"),
        dir: PRIMETTS_FILES_DIR,
        name: "number-zh.fst",
        bytes: 64_482,
        sha256: Some("743f402181fcfebf76cc2f0546b71fa26476e626fbe4e460fb7b4c3a7a8bd5bd"),
    },
];

/// `PrimeTTS`'s weights as published, an ONNX model, which is kept only
/// until it has been rewritten as [`crate::client::voice::PRIMETTS_WEIGHTS`].
pub const PRIMETTS_MODEL: File = File {
    url: primetts!("v21_mbistft_16k/primetts_v21_3voice.onnx"),
    dir: PRIMETTS_FILES_DIR,
    name: "primetts_v21_3voice.onnx",
    bytes: 116_947_806,
    sha256: Some("0cf64ad010a9b92201222533900ece31562a0181e7a8e435e5de83b3d72b4bdf"),
};

/// audio-cmn's recordings of words and syllables, packed at a pinned commit
/// by `scripts/pack-recordings.sh` and attached to a release of langdu's own
/// by the `recordings` workflow; the card plays its word from them.
pub const RECORDINGS: File = File {
    url: "https://github.com/SlightlyFunnyDeal/langdu/releases/download/recordings-f759a0f/audio-cmn-24k.zip",
    dir: "data/recordings",
    name: "audio-cmn-24k.zip",
    bytes: 46_835_323,
    sha256: Some("86cdfead97e2fbf74807086069b812183fdccddd954edfdb792fda8b19bca9fe"),
};

/// The window's text faces, packed from `assets/fonts/` by
/// `scripts/pack-fonts.sh` and attached to a release of langdu's own by the
/// `fonts` workflow. A langdu built without them reads them from it.
//
// shortcut: no checksum until that release is made; pin the released file's.
pub const FONTS: File = File {
    url: "https://github.com/SlightlyFunnyDeal/langdu/releases/download/fonts-1/langdu-fonts.zip",
    dir: "data/fonts",
    name: "fonts-1.zip",
    bytes: 33_778_381,
    sha256: None,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::paths::{DEFAULT_RECORDINGS, FONT_PACK};

    /// A file fetched anywhere else is one the reader never finds.
    #[test]
    fn every_file_lands_where_the_reader_looks() {
        let reads = [
            (&VOICE[..], VoiceKind::Qwen3.default_models()),
            (&TRANSLATOR[..], DEFAULT_TRANSLATOR),
            (&KOKORO_FILES[..], KOKORO_FILES_DIR),
            (&[KOKORO_CHECKPOINT][..], KOKORO_FILES_DIR),
            (&PRIMETTS_FILES[..], PRIMETTS_FILES_DIR),
            (&[PRIMETTS_MODEL][..], PRIMETTS_FILES_DIR),
        ];
        for (files, dir) in reads {
            for file in files {
                let to = file.under(Path::new(""));
                assert!(to.starts_with(dir), "{} is not under {dir}", to.display());
            }
        }
        assert_eq!(
            RECORDINGS.under(Path::new("")),
            Path::new(DEFAULT_RECORDINGS)
        );
        assert_eq!(FONTS.under(Path::new("")), Path::new(FONT_PACK));
    }

    fn revision(url: &str) -> &str {
        let (_, after) = url.split_once("/resolve/").expect("a resolve URL");
        after.split('/').next().expect("a revision")
    }

    /// Whether `pin` is a SHA-256, as hex.
    pub(super) fn is_digest(pin: Option<&str>) -> bool {
        pin.is_some_and(|pin| pin.len() == 64 && pin.bytes().all(|byte| byte.is_ascii_hexdigit()))
    }

    /// Every Hugging Face file is held to the commit it was read at and to
    /// the bytes it was checked at there.
    #[test]
    fn every_hugging_face_file_names_a_commit_and_its_digest() {
        let files = [
            &VOICE[..],
            &TRANSLATOR,
            &TRANSLATOR_1_7B,
            &KOKORO_FILES,
            &[KOKORO_CHECKPOINT],
            &PRIMETTS_FILES,
            &[PRIMETTS_MODEL],
        ];
        for file in files.into_iter().flatten() {
            let named = revision(file.url);
            assert!(
                named.len() == 40 && named.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "{} follows {named}",
                file.url
            );
            assert!(is_digest(file.sha256), "{} is unpinned", file.url);
        }
    }
}
