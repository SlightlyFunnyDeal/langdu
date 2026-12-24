//! The commands that open, follow and write out what is read.

use super::PATH_PARAM;
use crate::common::command::{CommandSpec, Group, Param, Requires, Source};

/// The page a web article is opened from, typed whole.
const URL_PARAM: &[Param] = &[Param {
    name: "url",
    source: Source::Free,
}];

pub const PAGE_OPEN: CommandSpec = CommandSpec {
    name: "page-open",
    aliases: &["網頁"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const PASTE_OPEN: CommandSpec = CommandSpec {
    name: "paste-open",
    aliases: &["貼上"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const RECENT_OPEN: CommandSpec = CommandSpec {
    name: "recent-open",
    aliases: &["最近"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const BOOK_OPEN: CommandSpec = CommandSpec {
    name: "book-open",
    aliases: &["開啟"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const CLIPBOARD_OPEN: CommandSpec = CommandSpec {
    name: "clipboard-open",
    aliases: &["開啟剪貼簿"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const ARTICLE_REFRESH: CommandSpec = CommandSpec {
    name: "article-refresh",
    aliases: &["重新取得文章"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Book),
};

pub const RECENT_REMOVE: CommandSpec = CommandSpec {
    name: "recent-remove",
    aliases: &["移除讀過的書"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const URL_OPEN: CommandSpec = CommandSpec {
    name: "url-open",
    aliases: &["開啟網址"],
    params: URL_PARAM,
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const IMPORT_LOAD: CommandSpec = CommandSpec {
    name: "import-load",
    aliases: &["讀取"],
    params: &[],
    requires: Requires::Importing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const IMPORT_CANCEL: CommandSpec = CommandSpec {
    name: "import-cancel",
    aliases: &["取消匯入"],
    params: &[],
    requires: Requires::Importing,
    is_offered: true,
    group: None,
};

pub const EXPORT: CommandSpec = CommandSpec {
    name: "export",
    aliases: &["匯出"],
    params: PATH_PARAM,
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Book),
};

pub const NEWS_OPEN: CommandSpec = CommandSpec {
    name: "news-open",
    aliases: &["新聞"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};

pub const NEWS_REFRESH: CommandSpec = CommandSpec {
    name: "news-refresh",
    aliases: &["更新新聞"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const NEWS_SOURCE: CommandSpec = CommandSpec {
    name: "news-source",
    aliases: &["新聞來源"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FEED_ADD: CommandSpec = CommandSpec {
    name: "feed-add",
    aliases: &["追蹤新聞來源"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FEED_REMOVE: CommandSpec = CommandSpec {
    name: "feed-remove",
    aliases: &["取消追蹤"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const NEWS_REMOVE: CommandSpec = CommandSpec {
    name: "news-remove",
    aliases: &["從新聞移除"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const NEWS_READ: CommandSpec = CommandSpec {
    name: "news-read",
    aliases: &["讀新聞"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const FIND_OPEN: CommandSpec = CommandSpec {
    name: "find-open",
    aliases: &["尋找"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Book),
};

pub const JUMP_BACK: CommandSpec = CommandSpec {
    name: "jump-back",
    aliases: &["返回原處"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Book),
};

pub const FIND_GO: CommandSpec = CommandSpec {
    name: "find-go",
    aliases: &["前往句子"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LINKS_OPEN: CommandSpec = CommandSpec {
    name: "links-open",
    aliases: &["連結"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Book),
};

pub const LINKS_READ: CommandSpec = CommandSpec {
    name: "links-read",
    aliases: &["開連結"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LINKS_LATER: CommandSpec = CommandSpec {
    name: "links-later",
    aliases: &["稍後讀連結"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: false,
    group: None,
};

pub const LATER_ADD: CommandSpec = CommandSpec {
    name: "later-add",
    aliases: &["稍後讀"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Book),
};
