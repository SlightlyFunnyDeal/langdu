//! The overlay's tabs: what configures the reader, a panel each.
//!
//! Only the panel in hand is spawned. A hidden one would still be moved by
//! the list keys, which act on every list in the overlay on top. A tab is
//! picked by a click on the strip, or by `[` `]` and the digits, which
//! trigger the strip's change; focus stays in the panel, so each panel's
//! own keys keep their meanings.

use std::borrow::Cow;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{
    Added, Commands, Component, Entity, Local, On, Query, Ref, Res, ResMut, Resource, With,
};
use bevy_ecs::system::{In, SystemParam};
use bevy_input_focus::{InputFocus, IsFocused, IsFocusedHelper};
use bevy_ui::{FlexDirection, Node, PositionType, Val};
use plurimus::ratatui_core::style::{Modifier, Style};
use plurimus::ratatui_core::symbols::border;
use plurimus::ratatui_core::text::Line;
use plurimus::render::Edge;
use plurimus::text::TextInput;
use plurimus::ui::style::{UiLabel, UiTheme};
use plurimus::ui::{PressFocusDisabled, ValueChange};
use plurimus::widgets::{
    SelectedTab, TabBarActiveStyle, TabBarLook, tab_bar, tab_item, tablist_self_update,
};
use rust_i18n::t;

use super::form::Changing;
use super::rows::{relabel, spawn_settings};
use super::{Field, Form, OVERLAY_COLS};
use crate::common::command::{Args, Outcome, other};
use crate::ui::chrome::about::spawn_about;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::dictionaries::{DictionariesRoot, spawn_dictionaries};
use crate::ui::chrome::layout::{BodyRect, filling, placed};
use crate::ui::chrome::news::spawn_sources;
use crate::ui::chrome::overlay::{BORDER, boxed};
use crate::ui::queue::board::{JobsRoot, queued, spawn_board};
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::tasks::Tasks;
use crate::ui::settings::{Preferences, SaidIn};
use crate::ui::text::display_width;

/// One of the overlay's tabs, in the order the strip shows them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    /// The settings themselves.
    #[default]
    Settings,
    /// What the queue holds.
    Jobs,
    /// The dictionaries a card offers.
    Dictionaries,
    /// The news feeds followed.
    Sources,
    /// What langdu is built from and fetches, and their licences.
    About,
}

impl Tab {
    /// Every tab, left to right.
    pub const ALL: [Self; 5] = [
        Self::Settings,
        Self::Jobs,
        Self::Dictionaries,
        Self::Sources,
        Self::About,
    ];

    /// What its tab says, `jobs` counting the work queued.
    fn label(self, jobs: usize) -> Cow<'static, str> {
        match self {
            Self::Settings => t!("tabs.settings"),
            Self::Jobs if jobs > 0 => t!("tabs.jobs.counted", count = jobs),
            Self::Jobs => t!("tabs.jobs"),
            Self::Dictionaries => t!("tabs.dictionaries"),
            Self::Sources => t!("tabs.sources"),
            Self::About => t!("tabs.about"),
        }
    }

    /// The tab `by` places along, wrapping at either end.
    fn stepped(self, by: isize) -> Self {
        let count = Self::ALL.len();
        let at = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        let next = (at as isize + by).rem_euclid(count as isize) as usize;
        Self::ALL[next]
    }
}

/// The tab last in hand, which the overlay opens on again this session.
#[derive(Debug, Default, Resource)]
pub struct LastTab(pub Tab);

/// The strip of tabs.
#[derive(Debug, Component)]
pub struct TabStrip;

/// Which tab a strip's item is.
#[derive(Debug, Clone, Copy, Component)]
pub struct TabOf(pub Tab);

/// Where the panel in hand is spawned.
#[derive(Debug, Component)]
pub struct PanelArea;

/// What a tab takes beside its label: its border and padding, either side.
const TAB_EDGES: u16 = 4;

/// What each tab says on a strip of `room` cells: its name, or where the
/// names do not all fit the number of the key that picks it, but for the
/// tab `in_hand`.
fn labels(in_hand: Tab, jobs: usize, room: u16) -> [Cow<'static, str>; Tab::ALL.len()] {
    let named = Tab::ALL.map(|tab| tab.label(jobs));
    let taken: u16 = (named.iter())
        .map(|name| display_width(name) + TAB_EDGES)
        .sum();
    if taken <= room {
        return named;
    }
    let mut numbered = named;
    for (at, name) in numbered.iter_mut().enumerate() {
        if Tab::ALL[at] != in_hand {
            *name = Cow::Owned((at + 1).to_string());
        }
    }
    numbered
}

/// Rows the strip stands above the box: its tabs' tops and labels. Their
/// bottoms lie on the box's top border, which is the strip's baseline.
const STRIP_ABOVE: f32 = 2.0;

/// The box, its top border two rows down the root.
fn under_strip() -> Node {
    Node {
        position_type: PositionType::Absolute,
        top: Val::Rem(STRIP_ABOVE),
        bottom: Val::ZERO,
        left: Val::ZERO,
        right: Val::ZERO,
        width: Val::Auto,
        height: Val::Auto,
        ..boxed()
    }
}

/// The strip, from the root's top down onto the box's top border, between
/// the box's corners.
fn strip_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        top: Val::ZERO,
        left: Val::Em(f32::from(BORDER)),
        right: Val::Em(f32::from(BORDER)),
        height: Val::Rem(STRIP_ABOVE + f32::from(BORDER)),
        ..Node::default()
    }
}

/// Spawns the strip of folder tabs on the root, standing on the box's top
/// border with `shown` open onto it, moves the box down under it, and
/// spawns the area the panel stands in, which it answers with.
pub(super) fn spawn_tabs(
    commands: &mut Commands,
    (root, inside): (Entity, Entity),
    shown: Tab,
    jobs: usize,
) -> Entity {
    commands.entity(inside).insert(under_strip());
    let strip = commands
        .spawn((
            TabStrip,
            tab_bar(),
            TabBarLook::default()
                .with_border(Some(border::ROUNDED))
                .with_joined(Some(Edge::Bottom)),
            placed(),
            strip_node(),
            ChildOf(root),
        ))
        .observe(tablist_self_update)
        .observe(switch_tab)
        .id();
    let mut selected = None;
    for tab in Tab::ALL {
        let item = commands
            .spawn((
                tab_item(Line::raw(tab.label(jobs))),
                TabOf(tab),
                PressFocusDisabled,
                ChildOf(strip),
            ))
            .id();
        if tab == shown {
            selected = Some(item);
        }
    }
    commands.entity(strip).insert(SelectedTab(selected));
    commands.spawn((PanelArea, column(), ChildOf(inside))).id()
}

/// A node filling its parent, its children one under another.
fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        ..filling()
    }
}

/// Spawns `tab`'s panel in `area`.
pub(super) fn spawn_panel(
    commands: &mut Commands,
    area: Entity,
    tab: Tab,
    (preferences, form): (&Preferences, &mut Form),
) {
    match tab {
        Tab::Settings => {
            *form = Form::default();
            spawn_settings(commands, area, preferences);
        }
        Tab::Jobs => {
            let panel = commands.spawn((JobsRoot, column(), ChildOf(area))).id();
            spawn_board(commands, panel);
        }
        Tab::Dictionaries => {
            let panel = (commands.spawn((DictionariesRoot, column(), ChildOf(area)))).id();
            spawn_dictionaries(commands, panel, &preferences.settings().dictionaries);
        }
        Tab::Sources => spawn_sources(commands, area, preferences.settings().feeds.len()),
        Tab::About => spawn_about(commands, area, preferences.screen()),
    }
}

/// What switching tabs reaches.
#[derive(SystemParam)]
pub struct Switching<'w, 's> {
    commands: Commands<'w, 's>,
    last: ResMut<'w, LastTab>,
    form: ResMut<'w, Form>,
    tabs: Query<'w, 's, &'static TabOf>,
    areas: Query<'w, 's, (Entity, Option<&'static Children>), With<PanelArea>>,
    typed: Query<'w, 's, (&'static Field, &'static TextInput)>,
    changing: Changing<'w>,
}

/// Puts the tab a change picked in hand: the settings keep what was typed
/// into a row, as leaving it does, the old panel goes, and the new one is
/// spawned in its place.
fn switch_tab(change: On<ValueChange<Option<Entity>>>, mut switching: Switching) {
    let Some(tab) = change
        .value
        .and_then(|item| switching.tabs.get(item).ok())
        .map(|of| of.0)
    else {
        return;
    };
    if tab == switching.last.0 {
        return;
    }
    if switching.last.0 == Tab::Settings {
        switching.changing.commit_typed(&switching.typed);
    }
    switching.last.0 = tab;
    let Ok((area, children)) = switching.areas.single() else {
        return;
    };
    for child in children.into_iter().flatten() {
        switching.commands.entity(*child).despawn();
    }
    let Switching {
        commands,
        form,
        changing,
        ..
    } = &mut switching;
    spawn_panel(commands, area, tab, (changing.preferences(), form));
}

/// What a command picking a tab reaches.
#[derive(SystemParam)]
pub struct Picking<'w, 's> {
    commands: Commands<'w, 's>,
    last: Res<'w, LastTab>,
    strips: Query<'w, 's, (Entity, &'static Children), With<TabStrip>>,
    tabs: Query<'w, 's, &'static TabOf>,
}

impl Picking<'_, '_> {
    /// Triggers the strip's change to `tab`, as a click on it would;
    /// nothing while no overlay stands.
    fn pick(&mut self, tab: Tab) -> Outcome {
        let Ok((strip, items)) = self.strips.single() else {
            return Outcome::Done;
        };
        let item = items
            .iter()
            .copied()
            .find(|item| self.tabs.get(*item).is_ok_and(|of| of.0 == tab));
        if let Some(item) = item {
            self.commands.trigger(ValueChange {
                source: strip,
                value: Some(item),
                is_final: true,
            });
        }
        Outcome::Done
    }
}

/// Puts the tab before the one in hand in hand, the last after the first.
pub fn previous_tab(_: In<Args>, mut picking: Picking) -> Outcome {
    let tab = picking.last.0.stepped(-1);
    picking.pick(tab)
}

/// Puts the tab after the one in hand in hand, the first after the last.
pub fn next_tab(_: In<Args>, mut picking: Picking) -> Outcome {
    let tab = picking.last.0.stepped(1);
    picking.pick(tab)
}

/// Puts the tab numbered from 1 in hand.
pub fn go_to_tab(In(args): In<Args>, mut picking: Picking) -> Outcome {
    let tab = args
        .positional(0)
        .and_then(|written| written.parse::<usize>().ok())
        .and_then(|number| number.checked_sub(1))
        .and_then(|at| Tab::ALL.get(at).copied());
    match tab {
        Some(tab) => picking.pick(tab),
        None => Outcome::refused(t!("tabs.no-such-tab", count = Tab::ALL.len())),
    }
}

/// Puts the Dictionaries tab in hand, opening the overlay on it where none
/// stands.
pub fn open_dictionaries(_: In<Args>, mut picking: Picking, registry: Res<Registry>) -> Outcome {
    if picking.strips.is_empty() {
        picking.commands.insert_resource(LastTab(Tab::Dictionaries));
        registry.run_line(&mut picking.commands, other::SETTINGS_OPEN.name);
        return Outcome::Done;
    }
    picking.pick(Tab::Dictionaries)
}

/// Keeps the tabs in the language said, the jobs' counting the work
/// queued.
///
/// The jobs and the tasks change as work is noted, every frame of an
/// export: the labels are built again only when the count or the language
/// moved, another tab was put in hand, the body changed size, or a strip
/// was spawned.
pub fn label_tabs(
    (jobs, tasks, said_in): (Res<Jobs>, Res<Tasks>, Res<SaidIn>),
    (last, body): (Res<LastTab>, Res<BodyRect>),
    strips: Query<(), Added<TabStrip>>,
    mut items: Query<(&TabOf, &mut UiLabel)>,
    mut drawn: Local<Option<(usize, Tab, u16)>>,
) {
    let is_moved =
        jobs.is_changed() || tasks.is_changed() || last.is_changed() || body.is_changed();
    if !is_moved && !said_in.is_changed() && strips.is_empty() {
        return;
    }
    let room = (body.0.width.min(OVERLAY_COLS)).saturating_sub(2 * BORDER);
    let now = (queued(&tasks, &jobs), last.0, room);
    if *drawn == Some(now) && !said_in.is_changed() && strips.is_empty() {
        return;
    }
    *drawn = Some(now);
    let labels = labels(last.0, now.0, room);
    for (of, mut label) in &mut items {
        let at = Tab::ALL.iter().position(|tab| *tab == of.0).unwrap_or(0);
        relabel(&mut label, labels[at].clone());
    }
}

/// Draws the tab in hand in the box's own colour, so it and the box read
/// as one folder: the theme's focused border while the keyboard is in the
/// overlay, as the box's is, and its plain one while a box stood over it
/// has the keyboard. The rest stay plain. Kept as the theme changes.
pub fn tint_tabs(
    (theme, focus): (Res<UiTheme>, Res<InputFocus>),
    within: IsFocusedHelper,
    mut strips: Query<(Ref<TabStrip>, &ChildOf, &mut TabBarActiveStyle)>,
) {
    for (strip, root, mut active) in &mut strips {
        if !strip.is_added() && !theme.is_changed() && !focus.is_changed() {
            continue;
        }
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let tint = if within.is_focus_within(root.parent()) {
            theme.focused.patch(bold)
        } else {
            bold
        };
        if active.0 != tint {
            active.0 = tint;
        }
    }
}
