//! Who the voice reads as, and the voice itself against the downloaded
//! files, which no CI run has.

use crate::common::clip::opus;

use super::PrimeVoice;
use crate::client::fixtures::fixture_reader;
use crate::client::voice::VoiceKind;
use crate::client::voice::serve::tests::fixture_checkpoints;

/// A sentence of the fixture dictionary's words, with a number the rules
/// write out and a mark the voice pauses at.
const SENTENCE: &str = "今天天氣很好，有25%的人。";

#[test]
fn a_speaker_is_one_of_the_names_the_voice_has() {
    assert_eq!(PrimeVoice::speaker("xinran"), Ok(0));
    assert_eq!(PrimeVoice::speaker("bowen"), Ok(2));
    let refusal = PrimeVoice::speaker("3").expect_err("no such speaker");
    assert!(
        ["xinran", "anchen", "bowen"]
            .iter()
            .all(|name| refusal.contains(name)),
        "{refusal}"
    );
}

/// The clip is at the rate the codec keeps, its marks are one a word in
/// the order of the sentence, the last of them at the clip's end, and
/// they are in the file as well as beside it.
#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_sentence_is_spoken_with_a_mark_where_each_word_is_left() {
    let kind = VoiceKind::PrimeTts;
    let checkpoints = fixture_checkpoints(kind, kind.default_speaker());
    let voice = PrimeVoice::open(&checkpoints, fixture_reader()).expect("the fetched voice");

    let spoken = voice.say(SENTENCE, 0).expect("it is said");

    assert_eq!(spoken.sample_rate(), 24_000);
    let marks = spoken.marks();
    let lasting = spoken.lasting().as_millis() as u32;
    assert_eq!(marks.len(), voice.reader.words(SENTENCE).len());
    assert!(marks.is_sorted_by_key(|mark| (mark.byte, mark.millis)));
    assert_eq!(
        marks.last().map(|mark| mark.byte as usize),
        Some(SENTENCE.len())
    );
    let ends = marks.last().expect("a mark").millis;
    assert!(ends.abs_diff(lasting) <= 1, "{ends}ms of {lasting}ms");
    assert!((2_000..8_000).contains(&lasting), "{lasting}ms");
    let read = opus::decode(spoken.encoded().to_vec()).expect("a clip");
    assert_eq!(read.marks(), marks);
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_line_with_nothing_to_say_is_a_clip_of_no_length() {
    let kind = VoiceKind::PrimeTts;
    let checkpoints = fixture_checkpoints(kind, "anchen");
    let voice = PrimeVoice::open(&checkpoints, fixture_reader()).expect("the fetched voice");

    let spoken = voice.say("★★★", 1).expect("it is kept");

    assert!(spoken.samples().is_empty() && spoken.marks().is_empty());
}
