//! What the form's rows, choices, boxes and headings are called, in the
//! language said.

use std::borrow::Cow;

use crate::client::settings::{FaceName, Language, Setting, ThemeName};
use rust_i18n::t;

use super::form::choice;
use super::{Field, Group};

/// What a row is called.
pub(super) fn label_of(field: Field) -> Cow<'static, str> {
    match field {
        Field::Language => t!("settings.language"),
        Field::Theme => t!("settings.theme"),
        Field::Face => t!("settings.face"),
        Field::Voice => t!("settings.voice"),
        Field::Speed => t!("settings.speed"),
        Field::Cpu => t!("settings.cpu"),
        Field::AutoQueue => t!("settings.auto-queue"),
        Field::AutoTranslate => t!("settings.auto-translate"),
        Field::Touch => t!("settings.touch"),
        Field::Pictures => t!("settings.pictures"),
        Field::PicturePause => t!("settings.picture-pause"),
        Field::Tones => t!("settings.tones"),
        Field::Pinyin => t!("settings.pinyin"),
        Field::CardReading => t!("settings.card-reading"),
        Field::Models => t!("settings.models"),
        Field::Dictionary => t!("settings.dictionary"),
        Field::Translator => t!("settings.translator"),
    }
}

/// What the `at`th choice of `field` is called.
pub(super) fn choice_label(field: Field, at: usize) -> Cow<'static, str> {
    match choice(field, at) {
        Some(Setting::Language(Language::Auto)) => t!("settings.language.auto"),
        Some(Setting::Language(Language::En)) => t!("settings.language.en"),
        Some(Setting::Language(Language::ZhHant)) => t!("settings.language.zh-hant"),
        Some(Setting::Theme(ThemeName::Auto)) => t!("settings.theme.auto"),
        Some(Setting::Theme(ThemeName::Light)) => t!("settings.theme.light"),
        Some(Setting::Theme(ThemeName::Dark)) => t!("settings.theme.dark"),
        Some(Setting::Face(FaceName::WenKai)) => t!("settings.face.wenkai"),
        Some(Setting::Face(FaceName::Sarasa)) => t!("settings.face.sarasa"),
        Some(Setting::CardReading(reading)) => reading.label(),
        _ => Cow::Borrowed(""),
    }
}

/// What a box says beside itself.
pub(super) fn box_label(field: Field) -> Cow<'static, str> {
    match field {
        Field::Cpu => t!("settings.cpu.label"),
        Field::Touch => t!("settings.touch.label"),
        Field::Pictures => t!("settings.pictures.label"),
        Field::PicturePause => t!("settings.picture-pause.label"),
        Field::Tones => t!("settings.tones.label"),
        Field::Pinyin => t!("settings.pinyin.label"),
        Field::AutoTranslate => t!("settings.auto-translate.label"),
        _ => t!("settings.auto-queue.label"),
    }
}

/// What a heading says.
pub(super) fn heading_of(group: Group) -> Cow<'static, str> {
    match group {
        Group::Reading => t!("settings.group.reading"),
        Group::Voice => t!("settings.group.voice"),
        Group::Device => t!("settings.group.device"),
        Group::Files => t!("settings.group.files"),
    }
}
