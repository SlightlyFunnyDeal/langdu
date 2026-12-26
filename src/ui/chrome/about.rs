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
use crate::ui::settings::Screen;

/// CC-CEDICT's credit, naming the edition built in, and its licence.
pub(super) fn cedict_credit(locale: &str) -> Credit {
    let date = built_in_cedict_date().unwrap_or_default();
    let credit = t!("about.cedict", locale = locale, date = date);
    (credit, Cow::Borrowed("CC BY-SA 4.0"))
}

/// A credit, and the licence it is under.
type Credit = (Cow<'static, str>, Cow<'static, str>);

/// The credits for `screen`, in the order the tab lists them: langdu, what
/// is built in, then what is downloaded. A page has its one voice and one
/// face, and lists nothing it does not carry.
pub(super) fn credits(locale: &str, screen: Screen) -> Vec<Credit> {
    let is_in_a_page = screen == Screen::Page;
    (built_in(locale).into_iter())
        .chain(downloaded(locale))
        .filter(|(is_there, _)| *is_there || !is_in_a_page)
        .map(|(_, credit)| credit)
        .collect()
}

/// langdu and what is built in, each with whether a page has it.
fn built_in(locale: &str) -> [(bool, Credit); 7] {
    let langdu = Cow::Borrowed(env!("CARGO_PKG_LICENSE"));
    let under = Cow::Borrowed;
    [
        (true, (t!("about.langdu", locale = locale), langdu)),
        (true, cedict_credit(locale)),
        (
            true,
            (t!("about.opencc", locale = locale), under("Apache-2.0")),
        ),
        (
            true,
            (t!("about.unihan", locale = locale), under("Unicode-3.0")),
        ),
        (
            false,
            (t!("about.wenkai", locale = locale), under("OFL-1.1")),
        ),
        (
            true,
            (t!("about.sarasa", locale = locale), under("OFL-1.1")),
        ),
        (false, (t!("about.noto", locale = locale), under("OFL-1.1"))),
    ]
}

/// What `langdu fetch` downloads, each with whether a page has it.
fn downloaded(locale: &str) -> [(bool, Credit); 9] {
    let apache = Cow::Borrowed("Apache-2.0");
    let under = Cow::Borrowed;
    let sherpa = t!("about.publishers-terms", locale = locale);
    let moe = under("CC BY-ND 3.0 TW");
    let prismvoice = under("MIT, BSD");
    let recordings = under("CC BY-SA");
    [
        (false, (t!("about.qwen3", locale = locale), apache.clone())),
        (
            false,
            (t!("about.translators", locale = locale), apache.clone()),
        ),
        (false, (t!("about.kokoro", locale = locale), apache.clone())),
        (false, (t!("about.sherpa", locale = locale), sherpa)),
        (true, (t!("about.primetts", locale = locale), apache)),
        (true, (t!("about.prismvoice", locale = locale), prismvoice)),
        (false, (t!("about.recordings", locale = locale), recordings)),
        (false, (t!("about.moe", locale = locale), moe)),
        (false, (t!("about.others", locale = locale), under(""))),
    ]
}

/// Spawns the credits for `screen` in `inside`, the cursor on the first.
pub fn spawn_about(commands: &mut Commands, inside: Entity, screen: Screen) {
    let rows: Vec<Entity> = (credits(&rust_i18n::locale(), screen).into_iter())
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
