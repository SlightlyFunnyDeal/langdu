//! What the reader is told of a model that failed: which file, sentence or
//! speaker it failed on, in the reader's language. Why it did is the
//! model's own English, which goes to the log.

use std::fmt::Display;
use std::path::Path;

use rust_i18n::t;

/// What a model that would not load from `dir` is refused with.
pub fn unloadable(dir: &Path, why: &crate::tts::Error) -> String {
    let path = dir.display();
    tracing::warn!(%why, %path, "the model would not load");
    t!("voice.model-unloadable", path = path).into_owned()
}

/// What a sentence a voice could not say is refused with.
pub fn unspeakable(sentence: &str, why: impl Display) -> String {
    tracing::warn!(%why, sentence, "the voice could not say it");
    t!("voice.unspeakable", sentence = sentence).into_owned()
}

/// What a sentence the translator gave no English for is refused with.
pub fn untranslatable(sentence: &str, why: impl Display) -> String {
    tracing::warn!(%why, sentence, "the translator could not put it in English");
    t!("voice.untranslatable", sentence = sentence).into_owned()
}

/// What a whole pass that failed is given up on with.
pub fn failed_pass(why: &crate::tts::Error) -> String {
    tracing::warn!(%why, "the pass failed");
    t!("voice.pass-failed").into_owned()
}

/// What a speaker that is not one of `speakers` is refused with.
pub fn not_a_speaker<'a>(spelled: &str, speakers: impl Iterator<Item = &'a str>) -> String {
    let speakers = speakers.collect::<Vec<_>>().join(", ");
    t!(
        "voice.speaker-not-named",
        speaker = spelled,
        speakers = speakers
    )
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::fixture_reader;
    use crate::client::voice::serve::settled;
    use crate::client::voice::serve::tests::fixture_checkpoints;
    use crate::client::voice::{Reply, Signals, Speech, VoiceKind};
    use crate::common::i18n::{self, Locale};
    use crate::test_process::in_own_process;
    use crate::tts::Error;

    /// What the app is told of a pass that ended in `error`.
    fn told(error: Error) -> String {
        let (outbox, inbox) = crate::client::wake::channel();
        settled(Err(error), true, &outbox, &Signals::default());
        match inbox.try_recv() {
            Ok(Reply::Abandoned(why)) => why,
            _ => panic!("the pass was not given up on"),
        }
    }

    /// A pass's failure is told in the reader's language alone, whatever
    /// failed. In a process of its own, since the locale is one for the
    /// whole process.
    #[test]
    fn a_failed_pass_says_none_of_the_models_english() {
        let test =
            "client::voice::serve::wording::tests::a_failed_pass_says_none_of_the_models_english";
        in_own_process(test, || {
            for (locale, said) in [
                (Locale::ZhHant, "模型出錯"),
                (Locale::En, "The model failed"),
            ] {
                i18n::set(locale);
                for error in [
                    Error::Tokenizer("a tokenizer's reason".to_owned()),
                    Error::Request("a request's reason".to_owned()),
                    Error::Device("a device's reason".to_owned()),
                    Error::Silent,
                    Error::Weights("a file's reason".to_owned()),
                    Error::Inconsistent("a dimension's reason".to_owned()),
                    Error::Cancelled,
                    Error::Mismatch {
                        missing: vec!["a.weight".to_owned()],
                        unused: Vec::new(),
                    },
                ] {
                    let english = error.to_string();
                    let why = told(error);
                    assert!(why.contains(said), "{why}");
                    assert!(!why.contains(&english), "{why}");
                }
            }
        });
    }

    /// Each names what failed, which the reader can look at, and leaves why
    /// to the log.
    #[test]
    fn a_failure_names_what_it_failed_on() {
        let test = "client::voice::serve::wording::tests::a_failure_names_what_it_failed_on";
        in_own_process(test, || {
            i18n::set(Locale::ZhHant);
            let weights = Error::Weights("a reason".to_owned());
            assert_eq!(
                unloadable(Path::new("/m/qwen3"), &weights),
                "無法載入 /m/qwen3"
            );
            assert_eq!(unspeakable("你好。", "a reason"), "無法朗讀：你好。");
            assert_eq!(untranslatable("你好。", "a reason"), "無法翻譯：你好。");
            assert_eq!(
                not_a_speaker("nobody", ["serena", "vivian"].into_iter()),
                "這個聲音的說話者是 serena, vivian，不是 nobody"
            );
        });
    }

    /// A speaker the Qwen3 checkpoint lacks fails the voice as it loads, as
    /// the other voices do, with the ones it has.
    #[test]
    #[ignore = "needs the downloaded model"]
    fn a_speaker_qwen3_lacks_is_refused_at_load() {
        let test = "client::voice::serve::wording::tests::a_speaker_qwen3_lacks_is_refused_at_load";
        in_own_process(test, || {
            let checkpoints = fixture_checkpoints(VoiceKind::Qwen3, "nobody");
            let (speech, synthesis) = Speech::spawn(checkpoints, fixture_reader(), true, Some(1));
            let replies = speech.wait_reply().replies;
            let Some(Reply::Loaded(Err(why))) = replies.first() else {
                panic!("the voice was not refused");
            };
            assert!(why.contains("nobody") && why.contains("vivian"), "{why}");
            synthesis.stop();
        });
    }
}
