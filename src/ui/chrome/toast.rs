//! What the reader is told, for as long as it is still news.
//!
//! Everything transient goes here rather than to the hint row: why a
//! command would not do what it was asked, what a clear took, and what the
//! queue has finished, and what the voice is doing. The row along the
//! bottom is then only keys, and a message is legible without competing
//! with them.
//!
//! plurimus draws them: each message is one of its toasts, stacked under
//! the frame's head at the right edge, newest on top, furthest from both
//! the hint row and the word a reader's eye is on. Each stands for a while,
//! its time left along its foot, and a click ends it sooner. [`Toasts`] is
//! what was told and still stands, which the toasts on screen follow.

use std::time::Duration;

use jiff::ZonedDateTime;

use bevy_app::App;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{
    Commands, Component, Entity, On, Query, Res, ResMut, Resource, With, Without,
};
use bevy_ui::widget::Text;
use bevy_ui::{AlignItems, FlexDirection, Node, PositionType, UiRect, Val};
use plurimus::bevy_picking::Pickable;
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::ratatui_core::style::Color;
use plurimus::ui::stack::GlobalZIndex;
use plurimus::widgets::{
    Toast, ToastDismissed, ToastKeys, ToastKind, ToastLook, ToastStack, ToastTheme, toast,
    toast_action,
};

use crate::common::keys::{Binding, spelled};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::guard::NOTICE_Z;
use crate::ui::chrome::keys::keyed;
use crate::ui::chrome::theme::Theme;

/// Over every overlay, since news is about whatever stands; only the
/// size guard's notice, which stands for the whole screen, is over it.
pub const TOAST_Z: GlobalZIndex = GlobalZIndex(NOTICE_Z.0 - 1);

/// How long news stands. Long enough to look up at, short enough that it
/// is gone before it could be read as being about something else.
const TOAST_WINDOW: Duration = Duration::from_secs(4);

/// How long a warning stands: what went wrong, or what was refused, is
/// what a reader is likeliest to have to read twice.
const WARNING_WINDOW: Duration = Duration::from_secs(8);

/// Whether a message is news, a warning or an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Something that went as asked.
    Info,
    /// Something refused, or gone wrong.
    Warning,
    /// Something gone wrong that stands until a click ends it.
    Error,
}

impl Kind {
    /// How long it stands; an error stands until it is ended.
    const fn window(self) -> Option<Duration> {
        match self {
            Self::Info => Some(TOAST_WINDOW),
            Self::Warning => Some(WARNING_WINDOW),
            Self::Error => None,
        }
    }

    /// The kind plurimus draws it as.
    const fn drawn_as(self) -> ToastKind {
        match self {
            Self::Info => ToastKind::INFO,
            Self::Warning => ToastKind::WARNING,
            Self::Error => ToastKind::ERROR,
        }
    }
}

/// One message as the session keeps it, after it has left the screen.
#[derive(Debug, Clone)]
pub struct Said {
    /// When it was said, on the reader's own clock.
    pub at: ZonedDateTime,
    /// What it said.
    pub text: String,
    /// Whether it was a warning.
    pub kind: Kind,
}

/// How many timed messages stand at once. Past this the oldest of them
/// goes, since a stack taller than a reader glances at is a wall rather
/// than news; what stays until it is ended is never pushed out.
const MOST_TOASTS: usize = 4;

/// How much of the screen's width a toast takes before it wraps.
const TOAST_MEASURE: f32 = 66.0;

/// Cells left between the stack and the edge it hangs from.
const TOAST_MARGIN: f32 = 1.0;

/// Names one message, so that something whose meaning depends on being
/// read can ask whether it is still on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Told(u64);

/// One message standing: what it says, as what, and for how long.
///
/// The window is per message rather than one for the stack, because a
/// message whose meaning depends on being read - the offer a second `X`
/// takes up - has to stand for exactly as long as it means something.
#[derive(Debug)]
struct Standing {
    said: String,
    kind: Kind,
    window: Option<Duration>,
    told: u64,
    action: Option<Action>,
}

/// What a toast offers to do: a key the reader has bound, and the words for
/// what it does. A click on it runs what the key runs.
#[derive(Debug, Clone)]
struct Action {
    binding: Binding,
    label: String,
}

/// What the reader has been told: what still stands, newest first, and
/// everything said this session, oldest first.
#[derive(Debug, Default, Resource)]
pub struct Toasts {
    stack: Vec<Standing>,
    told: u64,
    journal: Vec<Said>,
}

impl Toasts {
    /// Says `said` as news, above whatever was already standing.
    pub fn say(&mut self, said: impl Into<String>) {
        self.tell(Kind::Info, said);
    }

    /// Says `said` as a warning, which stands longer.
    pub fn warn(&mut self, said: impl Into<String>) {
        self.tell(Kind::Warning, said);
    }

    /// Says `said` as `kind`, answering with what is holding it.
    pub fn tell(&mut self, kind: Kind, said: impl Into<String>) -> Told {
        self.stand(kind, said.into(), kind.window())
    }

    /// Says `said` as news for `window` rather than for the usual while,
    /// answering with what is holding it: an offer has to be able to ask
    /// whether it is still on screen, since a stack this deep drops the
    /// oldest.
    pub fn say_for(&mut self, said: impl Into<String>, window: Duration) -> Told {
        self.stand(Kind::Info, said.into(), Some(window))
    }

    /// Says `said` as `kind` until it is ended or clicked away, for what is
    /// so for as long as it is: a voice broken, a download under way.
    pub fn stay(&mut self, kind: Kind, said: impl Into<String>) -> Told {
        self.stand(kind, said.into(), None)
    }

    /// Changes what `told` says where it stands, keeping its time; a message
    /// no longer standing is left as it was. The journal keeps what it first
    /// said, since a download would otherwise journal every step.
    pub fn update(&mut self, told: Told, said: impl Into<String>) {
        if let Some(standing) = self
            .stack
            .iter_mut()
            .find(|standing| standing.told == told.0)
        {
            standing.said = said.into();
        }
    }

    /// Has `told` offer `binding`, named by `label`: the key, and a click
    /// on the offer, run its line. A message no longer standing is left as
    /// it was, and one already on screen keeps what it was drawn with.
    pub fn offer(&mut self, told: Told, binding: Binding, label: impl Into<String>) {
        if let Some(standing) = self
            .stack
            .iter_mut()
            .find(|standing| standing.told == told.0)
        {
            standing.action = Some(Action {
                binding,
                label: label.into(),
            });
        }
    }

    /// Takes `told` off the screen, if it is still on it.
    pub fn end(&mut self, told: Told) {
        self.stack.retain(|standing| standing.told != told.0);
    }

    fn stand(&mut self, kind: Kind, said: String, window: Option<Duration>) -> Told {
        self.told += 1;
        self.journal.push(Said {
            at: ZonedDateTime::now(),
            text: said.clone(),
            kind,
        });
        self.stack.insert(
            0,
            Standing {
                said,
                kind,
                window,
                told: self.told,
                action: None,
            },
        );
        let is_timed = |standing: &Standing| standing.window.is_some();
        if self
            .stack
            .iter()
            .filter(|standing| is_timed(standing))
            .count()
            > MOST_TOASTS
            && let Some(oldest) = self.stack.iter().rposition(is_timed)
        {
            self.stack.remove(oldest);
        }
        Told(self.told)
    }

    /// Everything said this session, oldest first.
    #[must_use]
    pub fn journal(&self) -> &[Said] {
        &self.journal
    }

    /// Whether `told` is one of the messages still standing.
    pub fn is_standing(&self, told: Told) -> bool {
        self.stack.iter().any(|standing| standing.told == told.0)
    }

    /// What is still standing, newest first.
    #[cfg(test)]
    pub fn standing(&self) -> impl Iterator<Item = &str> {
        self.stack.iter().map(|standing| standing.said.as_str())
    }

    /// The newest of them, which is what a test reads.
    #[cfg(test)]
    pub fn latest(&self) -> Option<&str> {
        self.standing().next()
    }

    /// Lets every timed message lapse, where a test has no seconds to
    /// spend; what stays until it is ended stays.
    #[cfg(test)]
    pub fn pretend_lapsed(&mut self) {
        self.stack.retain(|standing| standing.window.is_none());
    }
}

/// The toast on screen that says the message told as this.
#[derive(Component, Debug, Clone, Copy)]
pub struct Telling(u64);

/// Keeps the toasts, their stack and their looks, and leaves a toast to a
/// click and its time: no key ends one, so Escape keeps its one meaning.
pub fn add_toasts(app: &mut App) {
    app.init_resource::<Toasts>();
    app.insert_resource(ToastKeys(Vec::new()));
    app.add_observer(forget_dismissed);
}

/// The stack the toasts hang in, at the top right of `body`, newest on
/// top.
pub fn spawn_toast_stack(commands: &mut Commands, body: Entity) {
    commands.spawn((
        // `Toasts` decides what stands, so plurimus pushes nothing out.
        ToastStack::new(usize::MAX),
        TOAST_Z,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Rem(0.0),
            right: Val::Em(TOAST_MARGIN),
            flex_direction: FlexDirection::ColumnReverse,
            align_items: AlignItems::End,
            ..Node::default()
        },
        ChildOf(body),
    ));
}

/// Puts on screen what was told and is not there yet, takes off what no
/// longer stands - a message pushed past the cap, ended, or one a test let
/// lapse - and rewords what was changed where it stands, but not its offer.
pub fn show_toasts(
    toasts: Res<Toasts>,
    stacks: Query<Entity, With<ToastStack>>,
    (shown, mut words): (
        Query<(Entity, &Telling, &Children)>,
        Query<&mut Text, Without<Runs>>,
    ),
    mut commands: Commands,
) {
    if !toasts.is_changed() {
        return;
    }
    let Ok(stack) = stacks.single() else {
        return;
    };
    for (toast, telling, children) in &shown {
        match toasts
            .stack
            .iter()
            .find(|standing| standing.told == telling.0)
        {
            None => commands.entity(toast).try_despawn(),
            Some(standing) => {
                for &child in children {
                    if let Ok(mut text) = words.get_mut(child)
                        && text.0 != standing.said
                    {
                        text.0.clone_from(&standing.said);
                    }
                }
            }
        }
    }
    // Oldest first, so the newest is the last child, on top.
    for standing in toasts.stack.iter().rev() {
        if shown
            .iter()
            .any(|(_, telling, _)| telling.0 == standing.told)
        {
            continue;
        }
        let life = standing.window.map_or_else(Toast::sticky, Toast::lasting);
        let toast = commands
            .spawn((
                toast(standing.kind.drawn_as(), standing.said.clone()),
                toast_node(),
                Telling(standing.told),
                // Nodes are picked only when marked: a click ends a toast.
                Pickable::default(),
                ChildOf(stack),
            ))
            .insert(life)
            .id();
        if let Some(action) = &standing.action {
            spawn_action(&mut commands, toast, action);
        }
    }
}

/// The line an action runs when it is clicked.
#[derive(Component, Debug, Clone, Copy)]
pub struct Runs(&'static str);

/// `action` on `toast`: plurimus's, which it colours, in cells. Its key is
/// langdu's own to run, which reads the press itself; plurimus's activation
/// of it, by the key or a click, is not observed, or the key would run
/// twice.
fn spawn_action(commands: &mut Commands, toast: Entity, action: &Action) {
    let Binding {
        key, held, line, ..
    } = action.binding;
    let chip = format!("{} {}", spelled(&key, held), action.label);
    commands
        .spawn((
            toast_action(chip, keyed(&action.binding)),
            Runs(line),
            Pickable::default(),
            ChildOf(toast),
        ))
        .insert(Node {
            margin: UiRect::left(Val::Em(1.0)),
            padding: UiRect::horizontal(Val::Em(1.0)),
            ..Node::default()
        })
        .observe(run_action);
}

/// Runs the action's line, as a click on a hint runs its binding's.
fn run_action(
    click: On<PointerClick>,
    runs: Query<&Runs>,
    registry: Res<Registry>,
    mut commands: Commands,
) {
    if click.button == PointerButton::Primary
        && let Ok(runs) = runs.get(click.entity)
    {
        registry.run_line(&mut commands, runs.0);
    }
}

/// A toast's frame in cells, where plurimus's is in pixels, which are cells
/// only in a terminal.
fn toast_node() -> Node {
    Node {
        border: UiRect::axes(Val::Em(1.0), Val::Rem(1.0)),
        padding: UiRect::horizontal(Val::Em(1.0)),
        max_width: Val::Vw(TOAST_MEASURE),
        ..Node::default()
    }
}

/// Forgets a message whose toast plurimus took off: its time ran out, or it
/// was clicked.
fn forget_dismissed(
    dismissed: On<ToastDismissed>,
    telling: Query<&Telling>,
    mut toasts: ResMut<Toasts>,
) {
    if let Ok(telling) = telling.get(dismissed.entity) {
        toasts.stack.retain(|standing| standing.told != telling.0);
    }
}

/// Draws the toasts in the theme: its paper and ink in its border's colour,
/// a warning's border in its warning colour, and the time left along the
/// foot in ink, which stands out from either border.
pub fn wear_toast_theme(theme: Res<Theme>, mut looks: ResMut<ToastTheme>) {
    if !theme.is_changed() {
        return;
    }
    let ground = theme.ground.map(|ground| (ground.fg, ground.bg));
    let (ink, paper) = ground.unwrap_or((Color::Reset, Color::Reset));
    let text = drawn(theme.toast.fg.unwrap_or(ink));
    let look = |border: Option<Color>, kind: Kind| {
        ToastLook::new(drawn(paper), drawn(border.unwrap_or(ink)), text)
            .with_life(kind.window())
            .with_countdown(text)
    };
    *looks = ToastTheme::default()
        .with(ToastKind::INFO, look(theme.border.fg, Kind::Info))
        .with(ToastKind::WARNING, look(theme.warning.fg, Kind::Warning))
        .with(ToastKind::ERROR, look(theme.warning.fg, Kind::Error));
}

/// `color` as a node is painted in; nothing for the terminal's own, which
/// no theme shipped uses.
fn drawn(color: Color) -> bevy_color::Color {
    match color {
        Color::Rgb(red, green, blue) => bevy_color::Color::srgb_u8(red, green, blue),
        _ => bevy_color::Color::NONE,
    }
}

pub mod voice;

#[cfg(test)]
mod tests;
