//! Every command the reader can run, as buttons a finger taps: filed under
//! its group, and a command that takes a value asking for it with taps
//! too - a page stepped to, a cache's scope picked - rather than a field.

use crate::common::command::argument::Cleared;
use crate::common::command::{
    Args, COMMANDS, CommandContext, CommandSpec, Group, Outcome, Source, other,
};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, On, Query, Ref, Res};
use bevy_ecs::system::In;
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::{Line, Span, Text};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::terminal::CellSize;
use plurimus::ui::Hovered;
use plurimus::ui::pointer::pointer_cell;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::hints::Press;
use crate::ui::chrome::hints::bar::label_of;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{fixed, growing, placed};
use crate::ui::chrome::overlay::{Standing, centred};
use crate::ui::chrome::theme::Look;
use crate::ui::reading::page::Paged;
use crate::ui::text::display_width;

/// How wide the sheet is at most: the page's measure and its margins.
const SHEET_COLS: u16 = 76;

/// How tall at most: every group's heading and its rows of buttons.
const SHEET_ROWS: u16 = 19;

/// Cells between two buttons on a row.
const BUTTON_GAP: &str = "  ";

/// What closes the sheet before a command it ran opens something else.
const CLOSE: &str = other::OVERLAY_CLOSE.name;

/// The sheet's root.
#[derive(Component, Debug, Default)]
pub struct SheetRoot;

/// What the sheet shows, and where each of its buttons was drawn.
#[derive(Component, Debug, Default)]
pub struct Sheet {
    view: View,
    targets: Vec<(Rect, Pick)>,
}

/// Which of its three faces the sheet shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum View {
    /// Every command, by group.
    #[default]
    Commands,
    /// A page, counted from nought, for the command named to go to.
    Page(&'static str, usize),
    /// Which of the cache the command named is to clear.
    Scope(&'static str),
}

/// What a button on the sheet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// Runs a command that takes nothing, or nothing it must be given.
    Run(&'static str),
    /// Asks for the page the command named goes to.
    AskPage(&'static str),
    /// Asks which of the cache the command named clears.
    AskScope(&'static str),
    /// Asks for this page in place of the one asked for.
    Step(&'static str, usize),
    /// Runs the command named on this page, counted from nought.
    Go(&'static str, usize),
    /// Runs the command named on this scope.
    Clear(&'static str, &'static str),
}

/// Opens the sheet over whatever holds the keyboard.
pub fn open_sheet(
    _: In<Args>,
    mut commands: Commands,
    mut standing: Standing<SheetRoot>,
) -> Outcome {
    let placement = centred(SHEET_COLS, SHEET_ROWS);
    let Some(inside) = standing.open(&mut commands, t!("sheet.title"), placement) else {
        return Outcome::Done;
    };
    commands
        .spawn((
            Sheet::default(),
            HoldsKeys(Holder::Sheet),
            TakesKeys,
            UiWidget::default(),
            Hovered::default(),
            placed(),
            growing(),
            ChildOf(inside),
        ))
        .observe(handle_sheet_click);
    Outcome::Done
}

/// Draws the face the sheet shows, and notes where each button went.
pub fn show_sheet(
    available: Res<Available>,
    (look, paged): (Look, Paged),
    mut sheets: Query<(&mut UiWidget, Ref<UiArea>, &mut Sheet)>,
) {
    let Ok((mut widget, area, mut sheet)) = sheets.single_mut() else {
        return;
    };
    let is_moved = sheet.is_changed() || area.is_changed() || look.is_changed();
    let is_paged = matches!(sheet.view, View::Page(..)) && paged.is_changed();
    if !is_moved && !available.is_changed() && !is_paged {
        return;
    }
    let mut drawn = Drawn::new(fixed(*area));
    let heading = look.theme().doc;
    match sheet.view {
        View::Commands => every_command(&mut drawn, &available, heading),
        View::Page(name, at) => page_asked(&mut drawn, (name, at), paged.pages.count(), heading),
        View::Scope(name) => scope_asked(&mut drawn, name, heading),
    }
    drawn.end_row();
    sheet.bypass_change_detection().targets = drawn.targets;
    *widget = UiWidget::new(Paragraph::new(Text::from(drawn.lines)));
}

/// Every command the reader can run now, as buttons under its group.
fn every_command(drawn: &mut Drawn, available: &CommandContext, heading: Style) {
    for group in Group::ALL {
        let mut listed = COMMANDS
            .iter()
            .filter(|spec| spec.group == Some(group) && available.unmet(spec.requires).is_none())
            .peekable();
        if listed.peek().is_none() {
            continue;
        }
        drawn.heading(&group.label(), heading);
        for spec in listed {
            let pick = pick_for(spec);
            drawn.button(&label_for(spec, pick), pick);
        }
        drawn.end_row();
    }
}

/// What a tap on a command's button does: one taking a page or a scope
/// asks for it, and any other runs bare.
fn pick_for(spec: &CommandSpec) -> Pick {
    match spec.params.first().map(|param| param.source) {
        Some(Source::Page) => Pick::AskPage(spec.name),
        Some(Source::Scope) => Pick::AskScope(spec.name),
        None | Some(Source::Free | Source::Direction | Source::Shift) => Pick::Run(spec.name),
    }
}

/// What a command's button says: as the row along the bottom says it, and
/// trailing off where a tap asks for more.
fn label_for(spec: &CommandSpec, pick: Pick) -> String {
    match pick {
        Pick::AskPage(_) | Pick::AskScope(_) => format!("{}…", spec.hint()),
        _ => label_of(Press::Line(spec.name), &spec.hint(), false),
    }
}

/// The page to go to, stepped either way, and the button that goes.
fn page_asked(drawn: &mut Drawn, (name, at): (&'static str, usize), pages: usize, heading: Style) {
    let onward = (at + 1).min(pages.saturating_sub(1));
    drawn.heading(&t!("sheet.page"), heading);
    drawn.end_row();
    drawn.button("‹", Pick::Step(name, at.saturating_sub(1)));
    drawn.text(&format!(" {} / {pages} ", at + 1));
    drawn.button("›", Pick::Step(name, onward));
    drawn.button(&t!("sheet.go"), Pick::Go(name, at));
}

/// The scopes the cache can be cleared to.
fn scope_asked(drawn: &mut Drawn, name: &'static str, heading: Style) {
    drawn.heading(&t!("sheet.scope.question"), heading);
    drawn.end_row();
    for (scope, cleared) in Cleared::SPELLINGS {
        let label = match cleared {
            Cleared::Text => t!("sheet.scope.text"),
            Cleared::Everything => t!("sheet.scope.all"),
        };
        drawn.button(&label, Pick::Clear(name, scope));
    }
}

/// The sheet's lines as they are built, and where each button lands.
struct Drawn {
    area: Rect,
    lines: Vec<Line<'static>>,
    row: Vec<Span<'static>>,
    x: u16,
    targets: Vec<(Rect, Pick)>,
}

impl Drawn {
    const fn new(area: Rect) -> Self {
        Self {
            area,
            lines: Vec::new(),
            row: Vec::new(),
            x: 0,
            targets: Vec::new(),
        }
    }

    fn heading(&mut self, said: &str, style: Style) {
        self.end_row();
        self.lines.push(Line::styled(said.to_owned(), style));
    }

    fn text(&mut self, said: &str) {
        self.x = self.x.saturating_add(display_width(said));
        self.row.push(Span::raw(said.to_owned()));
    }

    /// A button on the row, which wraps to the next when it would not fit.
    fn button(&mut self, label: &str, pick: Pick) {
        let said = format!("[ {label} ]");
        let width = display_width(&said);
        if self.x > 0 && self.x + display_width(BUTTON_GAP) + width > self.area.width {
            self.end_row();
        }
        if self.x > 0 {
            self.text(BUTTON_GAP);
        }
        let row = u16::try_from(self.lines.len()).unwrap_or(u16::MAX);
        let at = Rect::new(
            self.area.x + self.x,
            self.area.y.saturating_add(row),
            width,
            1,
        );
        self.targets.push((at, pick));
        self.text(&said);
    }

    fn end_row(&mut self) {
        if !self.row.is_empty() {
            self.lines.push(Line::from(std::mem::take(&mut self.row)));
            self.x = 0;
        }
    }
}

/// Acts on the button tapped: runs its command and puts the sheet away,
/// or turns the sheet to the face that asks what the command needs.
fn handle_sheet_click(
    click: On<PointerClick>,
    (cell, registry): (Res<CellSize>, Res<Registry>),
    mut sheets: Query<&mut Sheet>,
    paged: Paged,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok(mut sheet) = sheets.get_mut(click.entity) else {
        return;
    };
    let at = pointer_cell(&click.pointer, *cell);
    let Some(pick) = sheet
        .targets
        .iter()
        .find(|(rect, _)| rect.contains(at))
        .map(|(_, pick)| *pick)
    else {
        return;
    };
    let leave = |commands: &mut Commands, line: &str| {
        registry.run_line(commands, CLOSE);
        registry.run_line(commands, line);
    };
    match pick {
        Pick::Run(line) => leave(&mut commands, line),
        Pick::AskPage(name) => sheet.view = View::Page(name, paged.view.index()),
        Pick::AskScope(name) => sheet.view = View::Scope(name),
        Pick::Step(name, page) => sheet.view = View::Page(name, page),
        Pick::Go(name, page) => leave(&mut commands, &format!("{name} {}", page + 1)),
        Pick::Clear(name, scope) => leave(&mut commands, &format!("{name} {scope}")),
    }
}

#[cfg(test)]
mod tests;
