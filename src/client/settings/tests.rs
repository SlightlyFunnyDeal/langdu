mod feeds;
mod writing;

use std::path::PathBuf;

use super::file::parse;
use super::{
    CardReading, FaceName, Language, Setting, Settings, Speed, ThemeName, Unread, Zoom, read,
    write, write_shelf,
};
use crate::client::fixtures::temp_dir;
use crate::client::news::default_feeds;
use crate::client::shelf::Shelved;
use crate::client::voice::VoiceKind;

/// The doc's example, as a reader would leave it: comments, spacing and a
/// key the app does not know all belong to them, the last said.
const HAND_WRITTEN: &str = "\
# my settings
language = \"zh-Hant\"   # the reader's own
theme = \"dark\"
face = \"sarasa\"
voice = \"kokoro\"
speaker = \"3\"
cpu = true
auto_queue = false
auto_translate = true
touch = true
pictures = false
picture_pause = false
tones = true
pinyin = true
card_reading = \"both\"
speed = 1.25
zoom = 20
unknown = 1

[paths]
models = \"/m/kokoro\"
translator = \"/m/qwen3\"
dictionary = \"/d/cedict.u8\"
recordings = \"recordings.zip\"

[keys]
\"playback-toggle\" = [\"space\"]
\"dictionary-toggle\" = [\"enter\", \"d\"]

[[dictionaries]]
name = \"ABC\"
file = \"abc.ldict\"
enabled = false
fetched = \"kangxi\"

[[dictionaries]]
name = \"CC-CEDICT\"
";

/// What is said of `HAND_WRITTEN`: its one key the app does not know.
fn its_unknown_key() -> Unread {
    Unread::Key {
        key: "unknown".to_owned(),
    }
}

#[test]
fn no_file_is_every_default() {
    let dir = temp_dir("settings-absent");
    let (settings, unread) = read(&dir.join("config.toml"));
    assert_eq!(settings, Settings::default());
    assert_eq!(unread, []);
    assert_eq!(settings.theme, ThemeName::Auto);
    assert_eq!(settings.face, FaceName::WenKai);
    assert_eq!(settings.language, Language::Auto);
    assert!(settings.auto_queue);
    assert!(!settings.auto_translate, "English is made unasked");
    assert!(!settings.touch);
    assert!(settings.picture_pause);
    assert!(
        !settings.tones && !settings.pinyin,
        "a reading aid is on by default"
    );
    assert_eq!(settings.card_reading, CardReading::Pinyin);
}

#[test]
fn every_key_is_read() {
    let (settings, unread) = parse(HAND_WRITTEN);
    assert_eq!(unread, [its_unknown_key()]);
    assert_eq!(
        settings,
        Settings {
            language: Language::ZhHant,
            theme: ThemeName::Dark,
            face: FaceName::Sarasa,
            voice: VoiceKind::Kokoro,
            speaker: Some("3".to_owned()),
            cpu: true,
            auto_queue: false,
            auto_translate: true,
            touch: true,
            tones: true,
            pinyin: true,
            card_reading: CardReading::Both,
            pictures: false,
            picture_pause: false,
            speed: Speed::of(1.25).expect("a step"),
            zoom: Zoom::of(20).expect("a step"),
            models: Some(PathBuf::from("/m/kokoro")),
            translator: PathBuf::from("/m/qwen3"),
            dictionary: Some(PathBuf::from("/d/cedict.u8")),
            recordings: crate::client::paths::data_dir().join("recordings.zip"),
            dictionaries: vec![
                Shelved {
                    name: "ABC".to_owned(),
                    file: Some("abc.ldict".to_owned()),
                    is_enabled: false,
                    fetched: Some("kangxi".to_owned()),
                },
                Shelved::cedict(true),
            ],
            feeds: default_feeds(),
            keys: vec![
                ("playback-toggle".to_owned(), vec!["space".to_owned()]),
                (
                    "dictionary-toggle".to_owned(),
                    vec!["enter".to_owned(), "d".to_owned()]
                ),
            ],
        }
    );
}

/// A key no setting is kept at is said by its place, in `[paths]` and in a
/// row as at the top, and what is around it is read as ever.
#[test]
fn a_key_that_is_not_a_setting_is_said_by_its_place() {
    let (settings, unread) = parse(
        "volume = 1.25\nspeed = 1.25\n\n[paths]\nweights = \"/m\"\n\n\
         [[dictionaries]]\nname = \"ABC\"\nsource = \"x.ldict\"\nfile = \"abc.ldict\"\n\n\
         [[feeds]]\nname = \"甲\"\nurl = \"https://a.example/rss\"\nlink = \"x\"\n",
    );
    let keys: Vec<&str> = unread
        .iter()
        .map(|why| match why {
            Unread::Key { key } => key.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        keys,
        [
            "volume",
            "paths.weights",
            "dictionaries[0].source",
            "feeds[0].link"
        ]
    );
    assert_eq!(settings.speed, Speed::of(1.25).expect("a step"));
    let abc = settings.dictionaries.iter().find(|row| row.name == "ABC");
    assert_eq!(abc.and_then(|row| row.file.as_deref()), Some("abc.ldict"));
}

/// A key that does not read spoils only itself: it is said, and the rest
/// of the file is still taken.
#[test]
fn a_bad_key_is_said_and_falls_back_alone() {
    let (settings, unread) = parse(
        "theme = \"blue\"\ncard_reading = \"wade\"\nvoice = \"kokoro\"\ncpu = \"yes\"\n[paths]\ndictionary = 3\n\
         [keys]\nquit = \"q\"\n",
    );
    assert_eq!(
        unread,
        [
            Unread::Value {
                key: "theme".to_owned(),
                value: "\"blue\"".to_owned()
            },
            Unread::Value {
                key: "cpu".to_owned(),
                value: "\"yes\"".to_owned()
            },
            Unread::Value {
                key: "card_reading".to_owned(),
                value: "\"wade\"".to_owned()
            },
            Unread::Value {
                key: "paths.dictionary".to_owned(),
                value: "3".to_owned()
            },
            Unread::Value {
                key: "keys.quit".to_owned(),
                value: "\"q\"".to_owned()
            },
        ]
    );
    let defaults = Settings::default();
    assert_eq!(settings.theme, defaults.theme);
    assert_eq!(settings.card_reading, defaults.card_reading);
    assert_eq!(settings.cpu, defaults.cpu);
    assert_eq!(settings.dictionary, defaults.dictionary);
    assert_eq!(settings.voice, VoiceKind::Kokoro);
    assert_eq!(settings.keys, []);
}

#[test]
fn a_file_that_is_not_toml_is_every_default_and_never_written_over() {
    let dir = temp_dir("settings-broken");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(&path, "theme = [\n").expect("a file");

    let (settings, unread) = read(&path);
    assert_eq!(settings, Settings::default());
    assert!(matches!(&unread[..], [Unread::Syntax(_)]), "{unread:?}");
    assert!(write(&path, &Setting::Cpu(true)).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("still there"),
        "theme = [\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A key written back changes that key alone: the comment beside it, the
/// others, and a key the app does not know all stay as they were.
#[test]
fn a_key_written_back_keeps_the_rest_of_the_file() {
    let dir = temp_dir("settings-kept");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(&path, HAND_WRITTEN).expect("a file");

    write(&path, &Setting::Language(Language::En)).expect("written");
    write(&path, &Setting::Dictionary("/e/cedict.u8".to_owned())).expect("written");

    let kept = std::fs::read_to_string(&path).expect("the file");
    let expected = HAND_WRITTEN
        .replace("language = \"zh-Hant\"", "language = \"en\"")
        .replace("/d/cedict.u8", "/e/cedict.u8");
    assert_eq!(kept, expected);
    let _ = std::fs::remove_dir_all(dir);
}

/// The first key written makes the file, its directory and the table the
/// key is under, and what it writes reads back.
#[test]
fn the_first_key_written_makes_the_file() {
    let dir = temp_dir("settings-new");
    let path = dir.join("langdu").join("config.toml");

    write(&path, &Setting::Theme(ThemeName::Light)).expect("written");
    write(&path, &Setting::Face(FaceName::Sarasa)).expect("written");
    write(&path, &Setting::Translator("/m/qwen3".to_owned())).expect("written");
    write(&path, &Setting::AutoQueue(false)).expect("written");
    write(&path, &Setting::AutoTranslate(true)).expect("written");
    write(&path, &Setting::Touch(true)).expect("written");
    write(&path, &Setting::Tones(true)).expect("written");
    write(&path, &Setting::Pinyin(true)).expect("written");
    write(&path, &Setting::CardReading(CardReading::Zhuyin)).expect("written");
    write(&path, &Setting::Speed(Speed::of(0.75).expect("a step"))).expect("written");
    write(&path, &Setting::Zoom(Zoom::of(24).expect("a step"))).expect("written");

    let (settings, unread) = read(&path);
    assert_eq!(unread, []);
    assert_eq!(settings.speed, Speed::of(0.75).expect("a step"));
    assert_eq!(settings.zoom, Zoom::of(24).expect("a step"));
    assert_eq!(settings.theme, ThemeName::Light);
    assert_eq!(settings.face, FaceName::Sarasa);
    assert_eq!(settings.translator, PathBuf::from("/m/qwen3"));
    assert!(!settings.auto_queue);
    assert!(settings.auto_translate);
    assert!(settings.touch);
    assert!(
        settings.tones && settings.pinyin,
        "a reading aid did not read back"
    );
    assert_eq!(settings.card_reading, CardReading::Zhuyin);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_empty_speaker_or_models_is_the_voices_own() {
    let (settings, unread) = parse("speaker = \"\"\n[paths]\nmodels = \"\"\n");
    assert_eq!(unread, []);
    assert_eq!((settings.speaker, settings.models), (None, None));

    let mut applied = Settings::default();
    applied.apply(&Setting::Speaker("vivian".to_owned()));
    applied.apply(&Setting::Speaker(String::new()));
    assert_eq!(applied.speaker, None);
}

#[test]
fn every_name_reads_back_as_itself() {
    for language in Language::ALL {
        assert_eq!(Language::named(language.name()), Some(language));
    }
    for theme in ThemeName::ALL {
        assert_eq!(ThemeName::named(theme.name()), Some(theme));
    }
    // The theme in the terminal's own colours, which an older file names.
    assert_eq!(ThemeName::named("terminal"), Some(ThemeName::Auto));
    for face in FaceName::ALL {
        assert_eq!(FaceName::named(face.name()), Some(face));
    }
    for voice in VoiceKind::ALL {
        assert_eq!(VoiceKind::named(voice.name()), Some(voice));
    }
}

/// A row that names no dictionary, or one with no file that is not
/// CC-CEDICT, is said by where it stands and the rest are kept.
#[test]
fn a_dictionary_row_that_does_not_read_is_said_and_left_out() {
    let (settings, unread) = parse(
        "[[dictionaries]]\nname = \"ABC\"\nfile = \"abc.ldict\"\n\n\
         [[dictionaries]]\nname = \"沒有檔案\"\n\n\
         [[dictionaries]]\nfile = \"x.ldict\"\nenabled = \"yes\"\n",
    );
    let names: Vec<&str> = settings
        .dictionaries
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["CC-CEDICT", "ABC"]);
    let keys: Vec<&str> = unread
        .iter()
        .map(|why| match why {
            Unread::Value { key, .. } => key.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(keys, ["dictionaries[1]", "dictionaries[2]"]);
}

/// The list is written over whole, and the reader's own lines around it
/// are kept.
#[test]
fn the_dictionary_list_is_written_back_beside_what_the_reader_wrote() {
    let dir = temp_dir("settings-shelf");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("config.toml");
    std::fs::write(&path, HAND_WRITTEN).expect("written");
    let shelf = [Shelved::cedict(false)];

    write_shelf(&path, &shelf).expect("it writes");

    let text = std::fs::read_to_string(&path).expect("read back");
    assert!(text.starts_with("# my settings"), "{text}");
    let (settings, unread) = read(&path);
    assert_eq!(unread, [its_unknown_key()]);
    assert_eq!(settings.dictionaries, shelf);
    assert_eq!(settings.theme, ThemeName::Dark);
}

/// A speed is one of the steps, as a float or a whole number; one off the
/// steps is said and played at the speed the voice spoke at.
#[test]
fn a_speed_off_the_steps_is_said_and_plays_as_made() {
    assert_eq!(
        parse("speed = 2\n").0.speed,
        Speed::of(2.0).expect("a step")
    );
    for off in ["1.3", "3", "\"fast\""] {
        let (settings, unread) = parse(&format!("speed = {off}\n"));
        assert_eq!(settings.speed, Speed::default(), "{off}");
        assert_eq!(
            unread,
            [Unread::Value {
                key: "speed".to_owned(),
                value: off.to_owned(),
            }],
            "{off}"
        );
    }
}

/// Another voice takes the speaker and the directory out of the file with
/// it, however `paths` is spelled, and the voice already written leaves them.
#[test]
fn another_voice_is_written_without_the_last_one_s_speaker_and_directory() {
    let dir = temp_dir("settings-another-voice");
    let file = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    let block = "[paths]\nmodels = \"/m/kokoro\"\ntranslator = \"/m/qwen3\"\n";
    let inline = "paths = { models = \"/m/kokoro\", translator = \"/m/qwen3\" }\n";
    for paths in [block, inline] {
        let written = format!("voice = \"kokoro\"\nspeaker = \"5\"\n{paths}");
        std::fs::write(&file, written).expect("a settings file");

        write(&file, &Setting::Voice(VoiceKind::Kokoro)).expect("it is written");
        assert_eq!(read(&file).0.speaker.as_deref(), Some("5"));

        write(&file, &Setting::Voice(VoiceKind::PrimeTts)).expect("it is written");
        let (mut kept, unread) = read(&file);
        assert_eq!(unread, []);
        assert_eq!(kept.voice, VoiceKind::PrimeTts);
        assert_eq!((&kept.speaker, &kept.models), (&None, &None));
        assert_eq!(kept.translator, PathBuf::from("/m/qwen3"));

        kept.apply(&Setting::Speaker("bowen".to_owned()));
        kept.apply(&Setting::Voice(VoiceKind::PrimeTts));
        assert_eq!(kept.speaker.as_deref(), Some("bowen"));
        kept.apply(&Setting::Voice(VoiceKind::Qwen3));
        assert_eq!(kept.speaker, None);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A path in `[paths]` written relative is in the data directory, wherever
/// the reader was started; one written in full is where it says.
#[test]
fn a_relative_path_is_in_the_data_directory() {
    let (settings, _) = parse(
        "[paths]\nmodels = \"models/mine\"\ntranslator = \"/m/qwen3\"\ndictionary = \"mine.u8\"\n",
    );

    let data = crate::client::paths::data_dir();
    assert_eq!(settings.models, Some(data.join("models/mine")));
    assert_eq!(settings.translator, PathBuf::from("/m/qwen3"));
    assert_eq!(settings.dictionary, Some(data.join("mine.u8")));
    assert_eq!(
        settings.recordings,
        data.join("data/recordings/audio-cmn-24k.zip")
    );
}

/// The dictionary is the one built in until a file is named, and again once
/// the name is emptied, in the file as by a setting.
#[test]
fn an_unnamed_dictionary_is_the_one_built_in() {
    let mut settings = Settings::default();
    assert_eq!(settings.dictionary, None);
    settings.apply(&Setting::Dictionary("/d/mine.u8".to_owned()));
    assert_eq!(settings.dictionary, Some(PathBuf::from("/d/mine.u8")));
    settings.apply(&Setting::Dictionary(String::new()));
    assert_eq!(settings.dictionary, None);

    let (emptied, unread) = parse("[paths]\ndictionary = \"\"\n");
    assert_eq!((emptied.dictionary, unread), (None, Vec::new()));
}

/// A reader who names no voice hears Kokoro, which needs no graphics card.
#[test]
fn the_default_voice_is_kokoro() {
    assert_eq!(Settings::default().voice, VoiceKind::Kokoro);
    let (unnamed, _) = parse("speed = 1.25\n");
    assert_eq!(unnamed.voice, VoiceKind::Kokoro);
}
