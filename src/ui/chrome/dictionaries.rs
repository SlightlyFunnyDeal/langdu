//! The table of dictionaries, the settings overlay's Dictionaries tab: the
//! reader's own, which are enabled, in what order, and taking one off, with
//! those that can be fetched under them, each with its category.
//!
//! Reordering reaches the card at once. Importing, fetching, enabling,
//! disabling and removing change the words a text splits into, so the reader
//! is built again from the list, which `ui::book::reread` does.

use crate::client::files;
use crate::client::shelf::Shelved;
use crate::common::command::argument::Move;
use crate::common::command::{Args, Outcome, spellings};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{
    Commands, Component, Entity, Query, Ref, Res, ResMut, With, Without, World,
};
use bevy_ecs::system::{In, SystemParam};
use bevy_ui::{Node, Val};
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use details::DETAILS_ROWS;
pub use details::{DictionaryDetails, show_details};
#[cfg(target_arch = "wasm32")]
pub use import::import_chosen;
pub use import::{PickedFrom, open_import};
use offered::{Category, Row, Rows, Widths, offered_status};

use crate::ui::book::pieces::{Pieces, WantPiece, called};
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{fixed, growing, placed, rows};
use crate::ui::chrome::mouse::pick_clicked;
use crate::ui::chrome::overlay::{ListRows, ListTop, Pick, rows_in_view, spawn_pick_list};
use crate::ui::chrome::theme::Look;
use crate::ui::chrome::toast::Toasts;
use crate::ui::settings::{Preferences, Screen};

/// What marks an enabled dictionary, and one that is not.
const ENABLED: &str = "[x] ";
const DISABLED: &str = "[ ] ";

/// How many rows the list keeps before the details under it give way.
const LIST_LEAST: f32 = 4.0;

/// How much sooner the details give way than the list, which shrinks only
/// once they are gone.
const DETAILS_SHRINK: f32 = 1000.0;

/// The tab's panel; the header, the list and the details are the children.
#[derive(Component, Debug, Default)]
pub struct DictionariesRoot;

/// The row over the list naming its columns, which stays as the list
/// scrolls.
#[derive(Component, Debug)]
pub struct DictionariesHeader;

/// The list of dictionaries, its pick the row in hand.
#[derive(Component, Debug)]
pub struct DictionariesList;

/// Spawns the list in `inside`, `shelf` and what can be fetched beside it,
/// under the row naming its columns, the details of the dictionary in hand
/// under it.
pub fn spawn_dictionaries(commands: &mut Commands, inside: Entity, shelf: &[Shelved]) {
    let listed = Rows::of(shelf);
    commands.spawn((
        DictionariesHeader,
        UiWidget::default(),
        placed(),
        Node {
            flex_shrink: 0.0,
            ..rows(1.0)
        },
        ChildOf(inside),
    ));
    let list = (
        DictionariesList,
        HoldsKeys(Holder::Dictionaries),
        TakesKeys,
        Pick::first_of(listed.0.len()),
        listed,
        Cells::default(),
    );
    spawn_pick_list(commands, inside, list)
        .insert(Node {
            flex_basis: Val::Rem(LIST_LEAST),
            ..growing()
        })
        .observe(pick_clicked);
    commands.spawn((
        DictionaryDetails,
        UiWidget::default(),
        placed(),
        Node {
            flex_shrink: DETAILS_SHRINK,
            ..rows(DETAILS_ROWS)
        },
        ChildOf(inside),
    ));
}

/// The parts of the list that follow what there is to list.
type Drawn = (
    &'static mut UiWidget,
    Ref<'static, UiArea>,
    &'static mut ListTop,
    &'static mut Pick,
    &'static mut Rows,
    &'static mut Cells,
);

/// Every row's cells and the widths of the columns they take, built when
/// what they say changes rather than at every press; every row's, not
/// only those in view, so the columns stand still as the list scrolls.
#[derive(Component, Debug, Default)]
pub struct Cells {
    rows: Vec<[String; 4]>,
    widths: Widths,
}

impl Cells {
    /// The cells of `listed` on `screen`, over `shelf` and the fetches `pieces`
    /// holds.
    fn of(listed: &Rows, shelf: &[Shelved], pieces: &Pieces, screen: Screen) -> Self {
        let rows: Vec<[String; 4]> = (listed.0.iter())
            .map(|&row| cells_of(row, shelf, pieces, screen))
            .collect();
        let widths = Widths::taking(&rows);
        Self { rows, widths }
    }
}

/// Keeps the list showing the dictionaries as they stand, and how far those
/// being fetched have got, under the row naming its columns.
pub fn show_dictionaries(
    preferences: Res<Preferences>,
    pieces: Res<Pieces>,
    look: Look,
    mut lists: Query<Drawn, With<DictionariesList>>,
    mut headers: Query<&mut UiWidget, (With<DictionariesHeader>, Without<DictionariesList>)>,
) {
    let Ok((mut widget, area, mut top, mut pick, mut listed, mut cells)) = lists.single_mut()
    else {
        return;
    };
    let is_stale = preferences.is_changed() || pieces.is_changed() || look.is_changed();
    if !is_stale && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let shelf = &preferences.settings().dictionaries;
    if preferences.is_changed() {
        let now = Rows::of(shelf);
        pick.set_if_neq(now.carried(*pick, &listed));
        *listed = now;
    }
    let placed = fixed(*area);
    let (width, height) = (placed.width, placed.height);
    if is_stale || cells.rows.len() != listed.0.len() {
        *cells = Cells::of(&listed, shelf, &pieces, preferences.screen());
    }
    let theme = look.theme();
    let Cells { rows, widths } = &*cells;
    let lines = rows_in_view(&mut top, *pick, height, theme.picked, |at| {
        Line::raw(widths.row(rows[at].each_ref().map(String::as_str), width))
    });
    *widget = ListRows::widget(lines, Line::default());
    if let Ok(mut header) = headers.single_mut() {
        let named = Line::styled(widths.header(width), theme.heading);
        *header = UiWidget::new(Paragraph::new(named));
    }
}

/// The four cells of `row`: its mark, its name, its category and where it
/// stands - installed, or what a fetch on `screen` would take, or how far it has
/// got.
fn cells_of(row: Row, shelf: &[Shelved], pieces: &Pieces, screen: Screen) -> [String; 4] {
    match row {
        Row::Listed(place) => shelf.get(place).map_or_else(Default::default, |row| {
            let mark = if row.is_enabled { ENABLED } else { DISABLED };
            let category = Category::of(row);
            let status = if category == Category::BuiltIn {
                t!("dictionaries.built-in")
            } else {
                t!("dictionaries.installed")
            };
            [
                mark.to_owned(),
                row.name.clone(),
                category.label().into_owned(),
                status.into_owned(),
            ]
        }),
        Row::Offered(what) => [
            offered::UNMARKED.to_owned(),
            called(what),
            offered::Group::of(what)
                .map(|group| group.label().into_owned())
                .unwrap_or_default(),
            offered_status(what, pieces, screen),
        ],
    }
}

/// What changing the list reaches.
#[derive(SystemParam)]
pub struct Shelving<'w, 's> {
    preferences: ResMut<'w, Preferences>,
    toasts: ResMut<'w, Toasts>,
    lists: Query<'w, 's, (&'static mut Pick, &'static Rows), With<DictionariesList>>,
}

impl Shelving<'_, '_> {
    /// The reader's list as it stands, and which of it is picked; none where
    /// the pick is on one that can be fetched.
    fn picked(&self) -> Option<(Vec<Shelved>, usize)> {
        let (pick, listed) = self.lists.iter().next()?;
        let Some(Row::Listed(at)) = listed.0.get(pick.at()).copied() else {
            return None;
        };
        let rows = self.preferences.settings().dictionaries.clone();
        (at < rows.len()).then_some((rows, at))
    }

    fn keep(&mut self, rows: Vec<Shelved>) {
        if let Err(error) = self.preferences.reshelve(rows) {
            self.toasts.warn(error);
        }
    }
}

/// Enables the picked dictionary, or disables it.
pub fn toggle_dictionary(_: In<Args>, mut shelving: Shelving) -> Outcome {
    let Some((mut rows, at)) = shelving.picked() else {
        return Outcome::Done;
    };
    rows[at].is_enabled = !rows[at].is_enabled;
    shelving.keep(rows);
    Outcome::Done
}

/// Fetches the picked dictionary, where it is one the reader has not got, or
/// has their browser download it where only that may.
pub fn fetch_dictionary(
    _: In<Args>,
    lists: Query<(&Pick, &Rows), With<DictionariesList>>,
    preferences: Res<Preferences>,
    mut wants: MessageWriter<WantPiece>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    for (pick, listed) in &lists {
        let Some(&Row::Offered(what)) = listed.0.get(pick.at()) else {
            continue;
        };
        if what.is_offered(preferences.screen() == Screen::Page) {
            wants.write(WantPiece::of(what));
        } else if let Some(url) = what.dictionary_url() {
            files::download_outside(url);
            toasts.say(t!("dictionaries.by-hand.downloading"));
        }
    }
    Outcome::Done
}

/// Moves the picked dictionary one place up or down the list, which the
/// card follows at once.
pub fn move_dictionary(In(args): In<Args>, mut shelving: Shelving) -> Outcome {
    let offered = spellings(&Move::SPELLINGS);
    let Some(written) = args.positional(0) else {
        return Outcome::refused(t!("jobs.move-which-way", offered = offered));
    };
    let Some(moved) = Move::named(written) else {
        return Outcome::refused(t!(
            "jobs.no-such-shift",
            written = written,
            offered = offered
        ));
    };
    let Some((mut rows, at)) = shelving.picked() else {
        return Outcome::Done;
    };
    let to = match moved {
        Move::Up => at.checked_sub(1),
        Move::Down => Some(at + 1).filter(|&to| to < rows.len()),
    };
    let Some(to) = to else {
        return Outcome::Done;
    };
    rows.swap(at, to);
    shelving.keep(rows);
    for (mut pick, _) in &mut shelving.lists {
        *pick = pick.picking(to);
    }
    Outcome::Done
}

/// Asks before taking the picked dictionary off the list and deleting its
/// file. CC-CEDICT can only be disabled, which is said instead.
pub fn remove_dictionary(_: In<Args>, shelving: Shelving, mut confirm: ResMut<Confirm>) -> Outcome {
    let Some((rows, at)) = shelving.picked() else {
        return Outcome::Done;
    };
    let row = &rows[at];
    if row.is_cedict() {
        return Outcome::refused(t!("dictionaries.cedict-stays"));
    }
    let name = row.name.clone();
    confirm.ask_destructive(
        t!("confirm.remove-dictionary.title"),
        t!("confirm.remove-dictionary.message", name = name),
        t!("confirm.remove-dictionary.primary"),
        move |world: &mut World| {
            let removed = world.resource_mut::<Preferences>().remove_dictionary(&name);
            if let Err(error) = removed {
                world.resource_mut::<Toasts>().warn(error);
            }
        },
    );
    Outcome::Done
}

mod details;
mod import;
mod offered;
#[cfg(test)]
mod tests;
