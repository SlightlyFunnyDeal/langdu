//! The settings overlay's About tab: what langdu is built from and what it
//! fetches, each with where it comes from and the licence it is under, as
//! those licences ask a copy to say.

use std::borrow::Cow;

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Entity};
use plurimus::ratatui_core::text::Line;
use plurimus::widgets::{ListItemTrailing, list_item};
use rust_i18n::t;

use crate::dictionary::built_in_cedict_date;
use crate::ui::chrome::form::list_of_rows;
use crate::ui::chrome::keys::{Holder, HoldsKeys};
use crate::ui::chrome::layout::filling;

/// CC-CEDICT's credit, naming the edition built in, and its licence.
pub(super) fn cedict_credit(locale: &str) -> (Cow<'static, str>, Cow<'static, str>) {
    let date = built_in_cedict_date().unwrap_or_default();
    let credit = t!("about.cedict", locale = locale, date = date);
    (credit, Cow::Borrowed("CC BY-SA 4.0"))
}

/// Each credit, and the licence it is under, in the order the tab lists
/// them: langdu, what is built in, then what `langdu fetch` downloads.
pub(super) fn credits(locale: &str) -> [(Cow<'static, str>, Cow<'static, str>); 16] {
    let named = Cow::Borrowed;
    [
        (
            t!("about.langdu", locale = locale),
            named(env!("CARGO_PKG_LICENSE")),
        ),
        cedict_credit(locale),
        (t!("about.opencc", locale = locale), named("Apache-2.0")),
        (t!("about.unihan", locale = locale), named("Unicode-3.0")),
        (t!("about.wenkai", locale = locale), named("OFL-1.1")),
        (t!("about.sarasa", locale = locale), named("OFL-1.1")),
        (t!("about.noto", locale = locale), named("OFL-1.1")),
        (t!("about.qwen3", locale = locale), named("Apache-2.0")),
        (
            t!("about.translators", locale = locale),
            named("Apache-2.0"),
        ),
        (t!("about.kokoro", locale = locale), named("Apache-2.0")),
        (
            t!("about.sherpa", locale = locale),
            t!("about.publishers-terms", locale = locale),
        ),
        (t!("about.primetts", locale = locale), named("Apache-2.0")),
        (t!("about.prismvoice", locale = locale), named("MIT, BSD")),
        (t!("about.recordings", locale = locale), named("CC BY-SA")),
        (t!("about.moe", locale = locale), named("CC BY-ND 3.0 TW")),
        (t!("about.others", locale = locale), named("")),
    ]
}

/// Spawns the credits in `inside`, the cursor on the first.
pub fn spawn_about(commands: &mut Commands, inside: Entity) {
    let rows: Vec<Entity> = (credits(&rust_i18n::locale()).into_iter())
        .map(|(credit, licence)| {
            let trailing = ListItemTrailing(Line::raw(licence));
            commands
                .spawn((list_item(credit.into_owned()), trailing))
                .id()
        })
        .collect();
    commands
        .spawn((
            HoldsKeys(Holder::About),
            list_of_rows(rows.first().copied()),
            filling(),
            ChildOf(inside),
        ))
        .add_children(&rows);
}
