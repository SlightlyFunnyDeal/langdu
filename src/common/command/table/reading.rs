//! The commands that move through the text and set how it is shown.

use crate::common::command::{CommandSpec, Group, Param, Requires, Source};

const PAGE_PARAM: &[Param] = &[Param {
    name: "page",
    source: Source::Page,
}];

const DIRECTION_PARAM: &[Param] = &[Param {
    name: "direction",
    source: Source::Direction,
}];

pub const PAGE_NEXT: CommandSpec = CommandSpec {
    name: "page-next",
    aliases: &["下一頁"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const PAGE_PREVIOUS: CommandSpec = CommandSpec {
    name: "page-previous",
    aliases: &["上一頁"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const TRANSLATION_TOGGLE: CommandSpec = CommandSpec {
    name: "translation-toggle",
    aliases: &["翻譯"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const CONTENTS_TOGGLE: CommandSpec = CommandSpec {
    name: "contents-toggle",
    aliases: &["目錄"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const CONTENTS_CLOSE: CommandSpec = CommandSpec {
    name: "contents-close",
    aliases: &["關閉目錄"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const CHAPTER_NEXT: CommandSpec = CommandSpec {
    name: "chapter-next",
    aliases: &["下一章"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const CHAPTER_PREVIOUS: CommandSpec = CommandSpec {
    name: "chapter-previous",
    aliases: &["上一章"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const PAGE_GO: CommandSpec = CommandSpec {
    name: "page-go",
    aliases: &["跳頁"],
    params: PAGE_PARAM,
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const SENTENCE_NEXT: CommandSpec = CommandSpec {
    name: "sentence-next",
    aliases: &["下一句"],
    params: &[],
    requires: Requires::TextOrReading,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const SENTENCE_PREVIOUS: CommandSpec = CommandSpec {
    name: "sentence-previous",
    aliases: &["上一句"],
    params: &[],
    requires: Requires::TextOrReading,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const FOCUS_MOVE: CommandSpec = CommandSpec {
    name: "focus-move",
    aliases: &["移動焦點"],
    params: DIRECTION_PARAM,
    requires: Requires::Book,
    is_offered: true,
    group: None,
};

pub const FOCUS_PART: CommandSpec = CommandSpec {
    name: "focus-part",
    aliases: &["詞內"],
    params: DIRECTION_PARAM,
    requires: Requires::Text,
    is_offered: true,
    group: None,
};

pub const FOCUS_STRIDE: CommandSpec = CommandSpec {
    name: "focus-stride",
    aliases: &["跨步"],
    params: DIRECTION_PARAM,
    requires: Requires::Book,
    is_offered: true,
    group: None,
};

pub const CHAPTER_MOVE: CommandSpec = CommandSpec {
    name: "chapter-move",
    aliases: &["換章"],
    params: DIRECTION_PARAM,
    requires: Requires::Book,
    is_offered: true,
    group: None,
};

pub const LINE_START: CommandSpec = CommandSpec {
    name: "line-start",
    aliases: &["行首"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const LINE_END: CommandSpec = CommandSpec {
    name: "line-end",
    aliases: &["行尾"],
    params: &[],
    requires: Requires::Text,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const ORIENTATION_TOGGLE: CommandSpec = CommandSpec {
    name: "orientation-toggle",
    aliases: &["直橫"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const TONES_TOGGLE: CommandSpec = CommandSpec {
    name: "tones-toggle",
    aliases: &["聲調"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const PINYIN_TOGGLE: CommandSpec = CommandSpec {
    name: "pinyin-toggle",
    aliases: &["拼音"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Reading),
};

pub const CARD_READING_NEXT: CommandSpec = CommandSpec {
    name: "card-reading-next",
    aliases: &["卡片讀音"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Reading),
};
