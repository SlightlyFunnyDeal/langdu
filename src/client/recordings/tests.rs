use super::syllables::names;
use super::*;
use crate::client::fixtures::recordings_pack;

fn pack(name: &str) -> Recordings {
    Recordings::open(&recordings_pack(name)).expect("the fixture pack opens")
}

#[test]
fn a_recorded_word_is_its_own_recording() {
    let mut recordings = pack("recorded-word");

    let said = recordings
        .said("天氣", "天气", Some("tian1 qi4"))
        .expect("天氣 is recorded");

    let own = recordings
        .recorded("hsk/cmn-天气.mp3")
        .expect("the recording decodes");
    assert_eq!(said.sample_rate, 22_050);
    assert_eq!(said.samples.len(), own.samples.len());
    assert!(said.samples.iter().any(|sample| sample.abs() > SILENCE));
}

#[test]
fn an_unrecorded_word_is_its_syllables_without_the_silence_between() {
    let mut recordings = pack("unrecorded-word");
    let tian = recordings
        .recorded("syllabs/cmn-tian1.mp3")
        .expect("tian1 decodes");
    let qi = recordings
        .recorded("syllabs/cmn-qi4.mp3")
        .expect("qi4 decodes");

    let said = recordings
        .said("天氣", "天汽", Some("tian1 qi4"))
        .expect("its syllables are held");

    assert!(said.samples.len() < tian.samples.len() + qi.samples.len());
    assert!(said.samples.len() > tian.samples.len() / 4);
}

#[test]
fn a_word_with_a_syllable_not_recorded_is_not_said() {
    let mut recordings = pack("neutral");

    assert!(recordings.said("天嗎", "天吗", Some("tian1 ma5")).is_none());
    assert!(recordings.said("天天", "天天", None).is_none());
}

#[test]
fn a_pack_that_is_not_there_says_where_it_looked() {
    let missing = Path::new("/nowhere/pack.zip");

    let refused = Recordings::open(missing)
        .err()
        .expect("there is nothing to open");

    assert!(refused.starts_with("/nowhere/pack.zip: "), "{refused}");
}

#[test]
fn trimming_keeps_a_margin_of_the_silence_either_side() {
    let mut samples = vec![0.0; 1_000];
    samples[400..500].fill(0.5);

    let kept = trimmed(&samples, 1_000);

    assert_eq!(kept.len(), 100 + 2 * 20);
    assert_eq!(trimmed(&[0.0; 10], 1_000), [] as [f32; 0]);
}

/// Each reading named as audio-cmn names its recordings, ü as v, in the
/// tones the word is said in, and a reading with no tone not named.
#[test]
fn a_reading_is_named_as_it_is_said() {
    let rows = [
        ("綠", "lu:4", Some("lv4")),
        ("北京", "Bei3 jing1", Some("bei3 jing1")),
        ("天", "tian", None),
        ("你好", "ni3 hao3", Some("ni2 hao3")),
        ("一個", "yi1 ge5", Some("yi2 ge5")),
        ("不好", "bu4 hao3", Some("bu4 hao3")),
        // More syllables than characters.
        ("瓩", "qian1 wa3", Some("qian1 wa3")),
    ];
    for (word, pinyin, expected) in rows {
        let named = names(word, pinyin).map(|syllables| syllables.join(" "));
        assert_eq!(named.as_deref(), expected, "{word}");
    }
}
