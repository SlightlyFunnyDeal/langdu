//! The commands for everything else: the overlays, the settings, leaving.

use crate::common::command::{CommandSpec, Group, Param, Requires, Source};

const SCOPE_PARAM: &[Param] = &[Param {
    name: "scope",
    source: Source::Scope,
}];

/// Which of the settings overlay's tabs, counted from 1.
const TAB_PARAM: &[Param] = &[Param {
    name: "number",
    source: Source::Free,
}];

/// Which piece, by the name `langdu fetch` takes.
const PIECE_PARAM: &[Param] = &[Param {
    name: "name",
    source: Source::Free,
}];

/// Opens the palette, which does not offer it: it is already open.
pub const PALETTE_OPEN: CommandSpec = CommandSpec {
    name: "palette-open",
    aliases: &["指令"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

/// Opens every command as a sheet of buttons, which does not list it: it
/// is already open.
pub const SHEET_OPEN: CommandSpec = CommandSpec {
    name: "sheet-open",
    aliases: &["全部指令"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

/// Opens the help, which a hint bar always ends on where a key reaches it,
/// rather than ranking it among the rest: it is where every other key is
/// found.
pub const HELP_OPEN: CommandSpec = CommandSpec {
    name: "help-open",
    aliases: &["說明"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};

pub const CACHE_CLEAR: CommandSpec = CommandSpec {
    name: "cache-clear",
    aliases: &["清除快取"],
    params: SCOPE_PARAM,
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};

/// Downloads a voice, the translator, the recordings or a dictionary: the
/// voice in use, where none is named.
pub const FETCH: CommandSpec = CommandSpec {
    name: "fetch",
    aliases: &["下載"],
    params: PIECE_PARAM,
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const SETTINGS_OPEN: CommandSpec = CommandSpec {
    name: "settings-open",
    aliases: &["設定"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};

pub const DICTIONARIES_OPEN: CommandSpec = CommandSpec {
    name: "dictionaries-open",
    aliases: &["詞典"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};

pub const MESSAGES_OPEN: CommandSpec = CommandSpec {
    name: "messages-open",
    aliases: &["訊息"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};

pub const OVERLAY_CLOSE: CommandSpec = CommandSpec {
    name: "overlay-close",
    aliases: &["關閉"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_NEXT: CommandSpec = CommandSpec {
    name: "list-next",
    aliases: &["下一項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_PREVIOUS: CommandSpec = CommandSpec {
    name: "list-previous",
    aliases: &["上一項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_PAGE_DOWN: CommandSpec = CommandSpec {
    name: "list-page-down",
    aliases: &["列表下一頁"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_PAGE_UP: CommandSpec = CommandSpec {
    name: "list-page-up",
    aliases: &["列表上一頁"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_FIRST: CommandSpec = CommandSpec {
    name: "list-first",
    aliases: &["第一項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LIST_LAST: CommandSpec = CommandSpec {
    name: "list-last",
    aliases: &["最後一項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const CONFIRM_SWITCH: CommandSpec = CommandSpec {
    name: "confirm-switch",
    aliases: &["切換按鈕"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const CONFIRM_CANCEL: CommandSpec = CommandSpec {
    name: "confirm-cancel",
    aliases: &["取消詢問"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const TAB_PREVIOUS: CommandSpec = CommandSpec {
    name: "tab-previous",
    aliases: &["上一分頁"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const TAB_NEXT: CommandSpec = CommandSpec {
    name: "tab-next",
    aliases: &["下一分頁"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const TAB_GO: CommandSpec = CommandSpec {
    name: "tab-go",
    aliases: &["前往分頁"],
    params: TAB_PARAM,
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FORM_NEXT: CommandSpec = CommandSpec {
    name: "form-next",
    aliases: &["下一項設定"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FORM_PREVIOUS: CommandSpec = CommandSpec {
    name: "form-previous",
    aliases: &["上一項設定"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const CHOICE_NEXT: CommandSpec = CommandSpec {
    name: "choice-next",
    aliases: &["下一選項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const CHOICE_PREVIOUS: CommandSpec = CommandSpec {
    name: "choice-previous",
    aliases: &["上一選項"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const VOICE_PICK: CommandSpec = CommandSpec {
    name: "voice-pick",
    aliases: &["選聲音"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FORM_TOGGLE: CommandSpec = CommandSpec {
    name: "form-toggle",
    aliases: &["勾選"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const QUIT: CommandSpec = CommandSpec {
    name: "quit",
    aliases: &["離開"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Other),
};
