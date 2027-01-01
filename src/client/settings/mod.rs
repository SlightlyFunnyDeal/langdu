//! What the reader has set: `config.toml` under the XDG config directory,
//! read a key at a time and written back the same way.
//!
//! A key that does not read is said and falls back to its default rather
//! than refusing the file, and a key written back leaves every other line
//! of the file - comments included - as the reader wrote it.

mod file;
mod speed;
#[cfg(test)]
mod tests;
mod zoom;

use std::borrow::Cow;
use std::path::PathBuf;

use crate::common::i18n::Locale;
use rust_i18n::t;

use crate::client::news::{Feed, default_feeds};
use crate::client::paths::{DEFAULT_RECORDINGS, DEFAULT_TRANSLATOR, in_data};
use crate::client::session::VoiceSettings;
use crate::client::shelf::Shelved;
use crate::client::voice::VoiceKind;

pub use file::{CONFIG_FILE, read, write, write_feeds, write_shelf};
pub use speed::Speed;
pub use zoom::Zoom;

/// Which language the reader is spoken to in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    /// Whatever the platform says.
    #[default]
    Auto,
    /// English.
    En,
    /// Traditional Chinese.
    ZhHant,
}

impl Language {
    /// Every choice, in the order a reader is offered them.
    pub const ALL: [Self; 3] = [Self::Auto, Self::En, Self::ZhHant];

    /// How the file and the command line spell it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => Locale::En.code(),
            Self::ZhHant => Locale::ZhHant.code(),
        }
    }

    /// The choice spelled `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.name() == name)
    }

    /// The locale it comes to, where the platform asks for `system`.
    #[must_use]
    pub const fn locale(self, system: Locale) -> Locale {
        match self {
            Self::Auto => system,
            Self::En => Locale::En,
            Self::ZhHant => Locale::ZhHant,
        }
    }
}

/// Which look the reader is drawn in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThemeName {
    /// Light or dark, as the terminal says its ground is, or in a window as
    /// the desktop prefers; dark where neither says.
    #[default]
    Auto,
    /// Dark text on a light ground.
    Light,
    /// Light text on a dark ground.
    Dark,
}

impl ThemeName {
    /// Every theme, in the order a reader is offered them.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    /// How the file spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// The theme spelled `name`. `terminal`, a theme in the terminal's own
    /// colours that is no longer offered, is read as `auto`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.name() == name)
            .or_else(|| (name == "terminal").then_some(Self::Auto))
    }
}

/// Which built-in face the window draws in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FaceName {
    /// LXGW `WenKai` Mono TC, a kai face.
    #[default]
    WenKai,
    /// Sarasa Mono TC, a gothic face with a true bold.
    Sarasa,
}

impl FaceName {
    /// Every face, in the order a reader is offered them.
    pub const ALL: [Self; 2] = [Self::WenKai, Self::Sarasa];

    /// How the file spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::WenKai => "wenkai",
            Self::Sarasa => "sarasa",
        }
    }

    /// The face spelled `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|face| face.name() == name)
    }
}

/// What the dictionary card shows of a word's reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CardReading {
    /// Nothing, but for what a dictionary's own text says of it.
    None,
    /// The reading as the dictionary gives it, pinyin with its tone marks.
    #[default]
    Pinyin,
    /// Zhuyin in its place, where it can be put in zhuyin.
    Zhuyin,
    /// The reading, and its zhuyin with it.
    Both,
}

impl CardReading {
    /// Every choice, in the order a reader is offered them.
    pub const ALL: [Self; 4] = [Self::None, Self::Pinyin, Self::Zhuyin, Self::Both];

    /// How the file spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pinyin => "pinyin",
            Self::Zhuyin => "zhuyin",
            Self::Both => "both",
        }
    }

    /// The choice spelled `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.name() == name)
    }

    /// The choice after this one, round from the last to the first.
    #[must_use]
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|it| *it == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    /// What the reader is told it is.
    #[must_use]
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::None => t!("card-reading.none"),
            Self::Pinyin => t!("card-reading.pinyin"),
            Self::Zhuyin => t!("card-reading.zhuyin"),
            Self::Both => t!("card-reading.both"),
        }
    }
}

/// Everything the file can set, each its default where it sets nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a key of its own in the file"
)]
pub struct Settings {
    /// `language`.
    pub language: Language,
    /// `theme`.
    pub theme: ThemeName,
    /// `face`: what the window draws in; the terminal draws in its own.
    pub face: FaceName,
    /// `voice`.
    pub voice: VoiceKind,
    /// `speaker`; the voice's own default where unset.
    pub speaker: Option<String>,
    /// `cpu`: whether burn runs on the CPU.
    pub cpu: bool,
    /// `auto_queue`: whether a reading queues the chapter after it.
    pub auto_queue: bool,
    /// `auto_translate`: whether what is read aloud is translated as well.
    pub auto_translate: bool,
    /// `touch`: whether the terminal is laid out for a finger.
    pub touch: bool,
    /// `tones`: whether each character is coloured by its tone.
    pub tones: bool,
    /// `pinyin`: whether each horizontal line has its pinyin on the row
    /// under it.
    pub pinyin: bool,
    /// `card_reading`: what the card shows of a word's reading.
    pub card_reading: CardReading,
    /// `pictures`: whether a book's pictures are drawn, rather than marked
    /// by what they show, and a web article's are fetched with it.
    pub pictures: bool,
    /// `picture_pause`: whether the voice rests on a page that holds only a
    /// picture, rather than turning past it.
    pub picture_pause: bool,
    /// `speed`: how fast a clip is played.
    pub speed: Speed,
    /// `zoom`: how large a window draws its text, which a terminal leaves
    /// to itself.
    pub zoom: Zoom,
    /// `paths.models`; where the fetch leaves the voice, where unset.
    pub models: Option<PathBuf>,
    /// `paths.translator`.
    pub translator: PathBuf,
    /// `paths.dictionary`: a CC-CEDICT file read in place of the one built
    /// in, where set.
    pub dictionary: Option<PathBuf>,
    /// `paths.recordings`: the pack the card plays its word from.
    pub recordings: PathBuf,
    /// `[[dictionaries]]`: the dictionaries a card offers, in order, always
    /// with a row for CC-CEDICT, which goes first where the file has none.
    pub dictionaries: Vec<Shelved>,
    /// `[[feeds]]`: the news sources followed, in order; the defaults where
    /// the file lists none.
    pub feeds: Vec<Feed>,
    /// `[keys]`: each line named, and the keys it answers to instead, in
    /// the order the file has them.
    pub keys: Vec<(String, Vec<String>)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: ThemeName::default(),
            face: FaceName::default(),
            voice: VoiceKind::DEFAULT,
            speaker: None,
            cpu: false,
            auto_queue: true,
            auto_translate: false,
            touch: false,
            tones: false,
            pinyin: false,
            card_reading: CardReading::default(),
            pictures: true,
            picture_pause: true,
            speed: Speed::default(),
            zoom: Zoom::default(),
            models: None,
            translator: in_data(DEFAULT_TRANSLATOR),
            dictionary: None,
            recordings: in_data(DEFAULT_RECORDINGS),
            dictionaries: vec![Shelved::cedict(true)],
            feeds: default_feeds(),
            keys: Vec::new(),
        }
    }
}

impl Settings {
    /// What the voice is read aloud with, `batch` beside it being the
    /// command line's alone.
    #[must_use]
    pub fn voice_settings(&self, batch: Option<u16>) -> VoiceSettings {
        VoiceSettings {
            voice: self.voice,
            models: self.models.clone(),
            speaker: self.speaker.clone(),
            translator: self.translator.clone(),
            cpu: self.cpu,
            batch,
        }
    }

    /// Takes `setting` in place of what was set. Another voice leaves
    /// [`VOICES_OWN`] behind.
    pub fn apply(&mut self, setting: &Setting) {
        match setting {
            Setting::Language(language) => self.language = *language,
            Setting::Theme(theme) => self.theme = *theme,
            Setting::Face(face) => self.face = *face,
            Setting::Voice(voice) => {
                if *voice != self.voice {
                    for own in &VOICES_OWN {
                        self.apply(own);
                    }
                }
                self.voice = *voice;
            }
            Setting::Speaker(speaker) => self.speaker = unless_empty(speaker),
            Setting::Cpu(cpu) => self.cpu = *cpu,
            Setting::AutoQueue(auto_queue) => self.auto_queue = *auto_queue,
            Setting::AutoTranslate(is_on) => self.auto_translate = *is_on,
            Setting::Touch(touch) => self.touch = *touch,
            Setting::Pictures(pictures) => self.pictures = *pictures,
            Setting::PicturePause(picture_pause) => self.picture_pause = *picture_pause,
            Setting::Tones(tones) => self.tones = *tones,
            Setting::Pinyin(pinyin) => self.pinyin = *pinyin,
            Setting::CardReading(reading) => self.card_reading = *reading,
            Setting::Speed(speed) => self.speed = *speed,
            Setting::Zoom(zoom) => self.zoom = *zoom,
            Setting::Models(models) => self.models = file::path_unless_empty(models),
            Setting::Translator(translator) => self.translator = in_data(translator),
            Setting::Dictionary(dictionary) => {
                self.dictionary = file::path_unless_empty(dictionary);
            }
        }
    }
}

/// `text`, where it says anything.
fn unless_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

/// One key the file can be written back with, and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    /// `language`.
    Language(Language),
    /// `theme`.
    Theme(ThemeName),
    /// `face`.
    Face(FaceName),
    /// `voice`.
    Voice(VoiceKind),
    /// `speaker`; empty is the voice's own.
    Speaker(String),
    /// `cpu`.
    Cpu(bool),
    /// `auto_queue`.
    AutoQueue(bool),
    /// `auto_translate`.
    AutoTranslate(bool),
    /// `touch`.
    Touch(bool),
    /// `pictures`.
    Pictures(bool),
    /// `picture_pause`.
    PicturePause(bool),
    /// `tones`.
    Tones(bool),
    /// `pinyin`.
    Pinyin(bool),
    /// `card_reading`.
    CardReading(CardReading),
    /// `speed`.
    Speed(Speed),
    /// `zoom`.
    Zoom(Zoom),
    /// `paths.models`; empty is the voice's own.
    Models(String),
    /// `paths.translator`.
    Translator(String),
    /// `paths.dictionary`; empty is the one built in.
    Dictionary(String),
}

/// What another voice leaves behind, each as it is unset: it was the last
/// one's.
const VOICES_OWN: [Setting; 2] = [
    Setting::Speaker(String::new()),
    Setting::Models(String::new()),
];

/// What the file was not read for, each falling back to what it would be
/// without the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// The file is there and could not be read.
    File(String),
    /// The file is not TOML.
    Syntax(String),
    /// A key holds a value it does not take.
    Value {
        /// The key, as the file spells it: `paths.models`.
        key: String,
        /// The value, as the file has it.
        value: String,
    },
    /// A key no setting is kept at, which is left in the file and does
    /// nothing.
    Key {
        /// The key, as the file spells it: `paths.weights`.
        key: String,
    },
}

impl Unread {
    /// What the reader is told of it, in the language spoken now: the file
    /// is read before which that is has been settled.
    #[must_use]
    pub fn message(&self) -> Cow<'static, str> {
        match self {
            Self::File(error) => t!("settings.unreadable", file = CONFIG_FILE, error = error),
            Self::Syntax(error) => t!("settings.not-toml", file = CONFIG_FILE, error = error),
            Self::Value { key, value } => {
                t!(
                    "settings.bad-value",
                    file = CONFIG_FILE,
                    key = key,
                    value = value
                )
            }
            Self::Key { key } => t!("settings.unknown-key", file = CONFIG_FILE, key = key),
        }
    }
}
