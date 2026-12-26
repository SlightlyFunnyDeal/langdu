//! The rows under the Dictionaries tab's list: what the dictionary in hand
//! holds and where it came from, then its credit.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Component, Query, Ref, Res, With};
use plurimus::ratatui_widgets::paragraph::{Paragraph, Wrap};
use plurimus::widget::UiWidget;
use rust_i18n::t;

use super::DictionariesList;
use super::offered::{Row, Rows};
use crate::client::fetch::Fetchable;
use crate::client::shelf::{self, Shelved};
use crate::ui::chrome::about::cedict_credit;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::theme::Look;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::text::byte_size;

/// The rows under the list saying what the dictionary in hand holds and
/// where it came from, with its credit, or what the one that can be
/// fetched is.
#[derive(Component, Debug)]
pub struct DictionaryDetails;

/// How many rows the details wrap into: a row of counts, then a ministry
/// credit, the longest there is at 130 cells, three of the 64 the tab is
/// wide.
pub const DETAILS_ROWS: f32 = 4.0;

/// Keeps the details showing the dictionary in hand, read from the head
/// of its file, or what the one to fetch is, when the pick or the list
/// changes, which a press does, not a frame.
pub fn show_details(
    preferences: Res<Preferences>,
    look: Look,
    lists: Query<(Ref<Pick>, &Rows), With<DictionariesList>>,
    mut detailed: Query<&mut UiWidget, With<DictionaryDetails>>,
) {
    let (Ok((pick, listed)), Ok(mut widget)) = (lists.single(), detailed.single_mut()) else {
        return;
    };
    if !preferences.is_changed() && !look.is_changed() && !pick.is_changed() {
        return;
    }
    let credit = match listed.0.get(pick.at()) {
        Some(Row::Offered(what)) if what.is_offered(preferences.screen() == Screen::Page) => {
            Some(what.about())
        }
        Some(Row::Offered(what)) => {
            let how = t!("dictionaries.by-hand.how");
            Some(format!("{}\n{how}", what.about()))
        }
        Some(Row::Listed(at)) => (preferences.settings().dictionaries.get(*at))
            .map(|row| details_of(row, preferences.dictionaries_dir())),
        None => None,
    };
    let paragraph = Paragraph::new(credit.unwrap_or_default())
        .style(look.theme().doc)
        .wrap(Wrap { trim: true });
    *widget = UiWidget::new(paragraph);
}

/// What `row` holds, how large it is and where it came from, then its
/// credit; CC-CEDICT's is the one built in.
fn details_of(row: &Shelved, dir: &std::path::Path) -> String {
    if row.is_cedict() {
        let (credit, licence) = cedict_credit(&rust_i18n::locale());
        return format!("{credit}\n{licence}");
    }
    let origin = Fetchable::listing(row).map_or_else(
        || t!("dictionaries.details.imported"),
        |what| t!("dictionaries.details.fetched", name = what.name()),
    );
    let Some(details) = shelf::details(row, dir) else {
        return origin.into_owned();
    };
    let entries = t!("dictionaries.details.entries", count = details.entries);
    let counts = [entries.as_ref(), &byte_size(details.bytes), &origin].join(FACT_GAP);
    match details.credit {
        Some(credit) => format!("{counts}\n{credit}"),
        None => counts,
    }
}

/// What stands between two facts of the details.
const FACT_GAP: &str = " · ";
