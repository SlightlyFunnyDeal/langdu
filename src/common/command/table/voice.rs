//! The commands for the voice and its queue.

use super::SHIFT_PARAM;
use crate::common::command::{CommandSpec, Group, Requires};

pub const PLAYBACK_TOGGLE: CommandSpec = CommandSpec {
    name: "playback-toggle",
    aliases: &["朗讀"],
    params: &[],
    requires: Requires::TextOrReading,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const SENTENCE_REPLAY: CommandSpec = CommandSpec {
    name: "sentence-replay",
    aliases: &["重聽"],
    params: &[],
    requires: Requires::TextOrReading,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const SENTENCE_LOOP: CommandSpec = CommandSpec {
    name: "sentence-loop",
    aliases: &["循環"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const SENTENCE_SHADOW: CommandSpec = CommandSpec {
    name: "sentence-shadow",
    aliases: &["跟讀"],
    params: &[],
    requires: Requires::Book,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const RESPEAK: CommandSpec = CommandSpec {
    name: "respeak",
    aliases: &["重讀"],
    params: &[],
    requires: Requires::Speech,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const QUEUE_CHAPTER: CommandSpec = CommandSpec {
    name: "queue-chapter",
    aliases: &["排入本章"],
    params: &[],
    requires: Requires::Speech,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const QUEUE_BOOK: CommandSpec = CommandSpec {
    name: "queue-book",
    aliases: &["排入全書"],
    params: &[],
    requires: Requires::Speech,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const JOB_START: CommandSpec = CommandSpec {
    name: "job-start",
    aliases: &["開始"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const JOB_PAUSE: CommandSpec = CommandSpec {
    name: "job-pause",
    aliases: &["暫停"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const JOB_CANCEL: CommandSpec = CommandSpec {
    name: "job-cancel",
    aliases: &["取消"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const JOB_MOVE: CommandSpec = CommandSpec {
    name: "job-move",
    aliases: &["移動"],
    params: SHIFT_PARAM,
    requires: Requires::Nothing,
    is_offered: true,
    group: None,
};

pub const SPEED_SLOWER: CommandSpec = CommandSpec {
    name: "speed-slower",
    aliases: &["放慢"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const SPEED_FASTER: CommandSpec = CommandSpec {
    name: "speed-faster",
    aliases: &["加快"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const AUTO_QUEUE: CommandSpec = CommandSpec {
    name: "auto-queue",
    aliases: &["自動排程"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Voice),
};

pub const AUTO_TRANSLATE: CommandSpec = CommandSpec {
    name: "auto-translate",
    aliases: &["自動翻譯"],
    params: &[],
    requires: Requires::Nothing,
    is_offered: true,
    group: Some(Group::Voice),
};
