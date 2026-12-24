//! The commands for words, dictionaries and the English.

use super::{PATH_PARAM, SHIFT_PARAM};
use crate::common::command::{CommandSpec, Group, Requires};

pub const DICTIONARY_TOGGLE: CommandSpec = CommandSpec {
    name: "dictionary-toggle",
    aliases: &["字典"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Words),
};

pub const DICTIONARY_CLOSE: CommandSpec = CommandSpec {
    name: "dictionary-close",
    aliases: &["關閉字典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const CARD_DICTIONARY_PICK: CommandSpec = CommandSpec {
    name: "card-dictionary-pick",
    aliases: &["選這本詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const DICTIONARY_NEXT: CommandSpec = CommandSpec {
    name: "dictionary-next",
    aliases: &["下一本詞典"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Words),
};

pub const DICTIONARY_PREVIOUS: CommandSpec = CommandSpec {
    name: "dictionary-previous",
    aliases: &["上一本詞典"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Words),
};

pub const RETRANSLATE: CommandSpec = CommandSpec {
    name: "retranslate",
    aliases: &["重譯"],
    params: &[],
    requires: Requires::Translation,
    is_offered: true,
    group: Some(Group::Words),
};

pub const TRANSLATE_CHAPTER: CommandSpec = CommandSpec {
    name: "translate-chapter",
    aliases: &["翻譯本章"],
    params: &[],
    requires: Requires::Translation,
    is_offered: true,
    group: Some(Group::Words),
};

pub const TRANSLATE_BOOK: CommandSpec = CommandSpec {
    name: "translate-book",
    aliases: &["翻譯全書"],
    params: &[],
    requires: Requires::Translation,
    is_offered: true,
    group: Some(Group::Words),
};

pub const WORD_SAVE: CommandSpec = CommandSpec {
    name: "word-save",
    aliases: &["存詞"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Words),
};

pub const WORD_SPEAK: CommandSpec = CommandSpec {
    name: "word-speak",
    aliases: &["念"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Words),
};

pub const WORDS_OPEN: CommandSpec = CommandSpec {
    name: "words-open",
    aliases: &["生詞本"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Words),
};

pub const WORD_OPEN: CommandSpec = CommandSpec {
    name: "word-open",
    aliases: &["開啟存詞"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const WORD_REMOVE: CommandSpec = CommandSpec {
    name: "word-remove",
    aliases: &["移除存詞"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const WORDS_EXPORT: CommandSpec = CommandSpec {
    name: "words-export",
    aliases: &["匯出生詞"],
    params: PATH_PARAM,
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Words),
};

pub const DICTIONARY_ENABLE: CommandSpec = CommandSpec {
    name: "dictionary-enable",
    aliases: &["啟用詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const DICTIONARY_MOVE: CommandSpec = CommandSpec {
    name: "dictionary-move",
    aliases: &["移動詞典"],
    params: SHIFT_PARAM,
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const DICTIONARY_IMPORT: CommandSpec = CommandSpec {
    name: "dictionary-import",
    aliases: &["匯入詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Words),
};

pub const DICTIONARY_FETCH: CommandSpec = CommandSpec {
    name: "dictionary-fetch",
    aliases: &["下載詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const DICTIONARY_REMOVE: CommandSpec = CommandSpec {
    name: "dictionary-remove",
    aliases: &["移除詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};
