//! The rows of the Dictionaries tab: the reader's own list, then what can
//! still be fetched, by its category and then its name, each row in
//! columns.

#[cfg(test)]
mod tests;

use std::borrow::Cow;

use bevy_ecs::prelude::Component;
use rust_i18n::t;

use crate::client::fetch::Fetchable;
use crate::client::shelf::Shelved;
use crate::ui::book::pieces::{Pieces, called};
use crate::ui::chrome::overlay::{Pick, columns};
use crate::ui::settings::Screen;
use crate::ui::text::{byte_size, display_width, padded};

/// What stands where a listed dictionary's mark does, so that the names
/// line up.
pub const UNMARKED: &str = "    ";

/// What stands between the category and the status.
const COLUMN_GAP: &str = "  ";

/// The fewest cells a name is given beside its category, which goes where
/// there are fewer.
const NAME_LEAST: u16 = 12;

/// The category of the dictionaries that can be fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The Ministry of Education's, of Mandarin.
    Mandarin,
    /// The ministry's of Taiwanese, and of Hakka by its accents.
    Local,
    /// Of Buddhist texts.
    Buddhist,
    /// Of characters and words as classical texts use them.
    Classical,
}

impl Group {
    /// Every one of them, in the order they are listed.
    pub const ALL: [Self; 4] = [Self::Mandarin, Self::Local, Self::Buddhist, Self::Classical];

    /// What it holds, in the order it is listed.
    pub const fn holds(self) -> &'static [Fetchable] {
        match self {
            Self::Mandarin => &[
                Fetchable::MoeConcised,
                Fetchable::MoeRevised,
                Fetchable::MoeIdioms,
            ],
            Self::Local => &[
                Fetchable::MoeTaigi,
                Fetchable::MoeHakkaSixian,
                Fetchable::MoeHakkaHailu,
                Fetchable::MoeHakkaDapu,
                Fetchable::MoeHakkaRaoping,
                Fetchable::MoeHakkaZhaoan,
                Fetchable::MoeHakkaNansixian,
            ],
            Self::Buddhist => &[
                Fetchable::Soothill,
                Fetchable::Dingfubao,
                Fetchable::Nanshan,
                Fetchable::Dharmaraksa,
                Fetchable::NtiTerms,
                Fetchable::NtiNames,
                Fetchable::Huilin,
                Fetchable::FgsGlossary,
            ],
            Self::Classical => &[
                Fetchable::Kangxi,
                Fetchable::CnotesClassical,
                Fetchable::Yupian,
                Fetchable::Guangyun,
            ],
        }
    }

    /// The one holding `what`, if it is a dictionary.
    pub fn of(what: Fetchable) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|group| group.holds().contains(&what))
    }

    /// What its category column says.
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Mandarin => t!("dictionaries.group.mandarin"),
            Self::Local => t!("dictionaries.group.local"),
            Self::Buddhist => t!("dictionaries.group.buddhist"),
            Self::Classical => t!("dictionaries.group.classical"),
        }
    }
}

/// Where a dictionary on the reader's list came from, which its category
/// column says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// CC-CEDICT.
    BuiltIn,
    /// A fetch, of this group.
    Fetched(Group),
    /// A file the reader imported.
    Custom,
}

impl Category {
    /// The category of `row`: its fetch's group, by the fetch it records or,
    /// for a row written before rows recorded one, by its name.
    pub fn of(row: &Shelved) -> Self {
        if row.is_cedict() {
            return Self::BuiltIn;
        }
        Fetchable::listing(row)
            .and_then(Group::of)
            .map_or(Self::Custom, Self::Fetched)
    }

    /// What its column says.
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::BuiltIn => t!("dictionaries.built-in"),
            Self::Fetched(group) => group.label(),
            Self::Custom => t!("dictionaries.custom"),
        }
    }
}

/// One row of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// The dictionary at this place of the reader's list.
    Listed(usize),
    /// One the reader's list does not have, that a fetch would bring.
    Offered(Fetchable),
}

/// The rows as they are listed now, which the pick counts.
#[derive(Component, Debug, Default, Clone)]
pub struct Rows(pub Vec<Row>);

impl Rows {
    /// The rows for `shelf`: each of it, in its order, which is the card's;
    /// then what `shelf` does not list yet, by category and then by name.
    pub fn of(shelf: &[Shelved]) -> Self {
        let mut rows: Vec<Row> = (0..shelf.len()).map(Row::Listed).collect();
        for group in Group::ALL {
            let mut offered: Vec<(String, Fetchable)> = group
                .holds()
                .iter()
                .filter(|what| !what.is_listed_in(shelf))
                .map(|&what| (called(what), what))
                .collect();
            offered.sort_by(|(one, _), (other, _)| one.cmp(other));
            rows.extend(offered.into_iter().map(|(_, what)| Row::Offered(what)));
        }
        Self(rows)
    }

    /// `pick`, made over the rows of `before`, over these: on the same
    /// dictionary to fetch where it is still one, else on the first after
    /// it that still is; a pick on the reader's own list staying on it.
    pub fn carried(&self, pick: Pick, before: &Self) -> Pick {
        let place = match before.0.get(pick.at()) {
            Some(Row::Offered(_)) => before.0[pick.at()..]
                .iter()
                .find_map(|row| self.0.iter().position(|now| now == row)),
            Some(Row::Listed(_)) => self
                .0
                .iter()
                .take(pick.at().saturating_add(1))
                .rposition(|now| matches!(now, Row::Listed(_))),
            None => None,
        };
        let over = pick.over(self.0.len());
        place.map_or(over, |at| over.picking(at))
    }
}

/// The widths of the category and status columns, in cells: the widest
/// label of each there is to draw.
#[derive(Debug, Clone, Copy, Default)]
pub struct Widths {
    category: u16,
    status: u16,
}

impl Widths {
    /// Widths taking every row of `cells`, each a mark, a name, a category
    /// and a status, and the header's own.
    pub fn taking(cells: &[[String; 4]]) -> Self {
        let header = Self::sized(
            &t!("dictionaries.column.category"),
            &t!("dictionaries.column.status"),
        );
        cells
            .iter()
            .fold(header, |widths, [_, _, category, status]| {
                let row = Self::sized(category, status);
                Self {
                    category: widths.category.max(row.category),
                    status: widths.status.max(row.status),
                }
            })
    }

    fn sized(category: &str, status: &str) -> Self {
        Self {
            category: display_width(category),
            status: display_width(status),
        }
    }

    /// The row naming the columns, `width` cells wide.
    pub fn header(self, width: u16) -> String {
        self.row(
            [
                UNMARKED,
                &t!("dictionaries.column.name"),
                &t!("dictionaries.column.category"),
                &t!("dictionaries.column.status"),
            ],
            width,
        )
    }

    /// A row of a mark, a name, a category and a status, `width` cells
    /// wide, the name cut to the room the others leave; the category is left
    /// out where that is less than [`NAME_LEAST`].
    pub fn row(self, [mark, name, category, status]: [&str; 4], width: u16) -> String {
        let status = padded(status, self.status);
        let gaps = 2 * display_width(COLUMN_GAP);
        let beside = display_width(UNMARKED) + self.category + self.status + gaps;
        let right = if width.saturating_sub(beside) < NAME_LEAST {
            status
        } else {
            format!("{}{COLUMN_GAP}{status}", padded(category, self.category))
        };
        columns(mark, name, &right, width)
    }
}

/// What a dictionary to fetch on `screen` would take, or how far it has got;
/// one that is not fetched there is the reader's to add.
pub fn offered_status(what: Fetchable, pieces: &Pieces, screen: Screen) -> String {
    if !what.is_offered(screen == Screen::Page) {
        return t!("dictionaries.by-hand").into_owned();
    }
    match pieces.underway(what) {
        Some(underway) => underway.label(),
        None => match pieces.bytes_missing(what) {
            0 => t!("dictionaries.downloaded").into_owned(),
            missing => byte_size(missing),
        },
    }
}
