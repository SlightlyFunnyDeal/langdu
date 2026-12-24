//! How the reader looks, in one place: a palette of roles, and the styles
//! everything is drawn in, made from it.
//!
//! The page says where the audio stands as well as what the text is: the
//! sentence being played is picked out in colour, a sentence no clip
//! answers for yet is dimmed, and one already spoken is drawn plainly.
//!
//! The framework's own [`UiTheme`] styles the widgets this app assembles -
//! the contents list, the palette's pane, the paste box - by interaction
//! state, which is what a widget library can know about itself. It has no
//! room for what a reading means, so the marks over a page, the chrome
//! around it, and the rows the palette offers are named in [`Theme`]
//! instead. Both are made from one [`Palette`], so the two cannot come to
//! disagree. A widget that draws for itself is handed a copy, since nothing
//! below the drawing systems reaches a resource.

mod builtins;
mod ground;
#[cfg(test)]
mod tests;

use crate::client::settings::ThemeName;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use plurimus::ratatui_core::style::{Color, Modifier, Style};
use plurimus::ui::style::UiTheme;

use crate::ui::settings::{Preferences, SaidIn};

pub use ground::add_ground;

/// What a cell no widget coloured is drawn in, for a theme that decides
/// the ground rather than leaving it to the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ground {
    /// The text's colour.
    pub fg: Color,
    /// The ground's.
    pub bg: Color,
}

/// The roles a screen is coloured by. Everything drawn names a role, never
/// a colour, so a theme is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Plain text.
    pub text: Style,
    /// What is said about the text rather than the text: titles, docs.
    pub dim: Style,
    /// What is set apart to be noticed: a widget under the pointer.
    pub accent: Style,
    /// The word the reader is looking at.
    pub focus: Style,
    /// The row a list would act on.
    pub selection: Style,
    /// A frame's line.
    pub border: Style,
    /// A widget holding the keyboard.
    pub border_focused: Style,
    /// The sentence being read aloud.
    pub playing: Style,
    /// The word inside it the voice has reached.
    pub playing_word: Style,
    /// A sentence no clip answers for yet.
    pub unspoken: Style,
    /// The English under the page.
    pub translation: Style,
    /// What was refused or went wrong.
    pub warning: Style,
    /// What is working: the voice's badge.
    pub good: Style,
    /// A file the reader can open.
    pub openable: Style,
    /// A character in each of the four tones and the neutral one, when
    /// the page is coloured by tone.
    pub tones: [Style; 5],
    /// A sentence no clip answers for yet, over a tone's colour: a
    /// modifier only, so the colour still shows.
    pub toned_unspoken: Style,
    /// The sentence being read aloud, over a tone's colour.
    pub toned_playing: Style,
    /// How much of its ink a dimmed glyph keeps in a window, in percent,
    /// where the terminal would have dimmed it itself.
    pub dim_opacity: u8,
    /// The ground under everything, which every palette shipped has.
    pub ground: Option<Ground>,
}

impl Palette {
    /// The palette `name` comes to, `auto` reading the terminal's ground
    /// from what `COLORFGBG` says of it, `ground`.
    #[must_use]
    pub fn named(name: ThemeName, ground: Option<&str>) -> Self {
        match name {
            ThemeName::Auto => auto_for(ground),
            ThemeName::Light => builtins::LIGHT,
            ThemeName::Dark => builtins::DARK,
        }
    }

    /// The reader's own styles, each a role or one made from a role.
    #[must_use]
    pub const fn theme(&self) -> Theme {
        Theme {
            heading: self.text.add_modifier(Modifier::BOLD),
            focus: self.focus,
            playing: self.playing,
            playing_word: self.playing_word,
            unspoken: self.unspoken,
            tones: self.tones,
            toned_unspoken: self.toned_unspoken,
            toned_playing: self.toned_playing,
            dim_opacity: self.dim_opacity,
            translation: self.translation,
            pane_rule: self.dim,
            book_title: self.dim,
            badge: self.good,
            hint_key: self.text.add_modifier(Modifier::BOLD),
            sense_number: self.accent,
            picked: self.selection,
            unavailable: self.dim,
            doc: self.dim,
            toast: self.text,
            warning: self.warning,
            openable: self.openable,
            border: self.border,
            ground: self.ground,
        }
    }

    /// What the stock widgets are styled by.
    #[must_use]
    pub const fn ui_theme(&self) -> UiTheme {
        UiTheme::new()
            .with_normal(self.text)
            .with_hovered(self.accent)
            .with_pressed(self.focus)
            .with_disabled(self.dim)
            .with_focused(self.border_focused)
            .with_caret(self.focus)
            .with_selection(self.selection)
    }
}

/// The variable a terminal says its colours in: `foreground;background`,
/// each an index into its sixteen.
pub const GROUND_VARIABLE: &str = "COLORFGBG";

/// The backgrounds `COLORFGBG` names that are light.
const LIGHT_GROUNDS: [u8; 2] = [7, 15];

/// Light on a light ground, and dark on a dark one or where the ground is
/// not said or is neither.
fn auto_for(ground: Option<&str>) -> Palette {
    let background = ground
        .and_then(|ground| ground.rsplit(';').next())
        .and_then(|background| background.parse::<u8>().ok());
    match background {
        Some(index) if LIGHT_GROUNDS.contains(&index) => builtins::LIGHT,
        _ => builtins::DARK,
    }
}

/// Every style the reader draws its own text in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Resource)]
pub struct Theme {
    /// A heading, which is what the text says about itself.
    pub heading: Style,
    /// The word the reader is looking at.
    pub focus: Style,
    /// The sentence being read aloud.
    pub playing: Style,
    /// The word inside it the voice has reached.
    pub playing_word: Style,
    /// A sentence no clip answers for yet.
    pub unspoken: Style,
    /// A character in each tone, when the page is coloured by tone.
    pub tones: [Style; 5],
    /// A sentence no clip answers for yet, while coloured by tone.
    pub toned_unspoken: Style,
    /// The sentence being read aloud, while coloured by tone.
    pub toned_playing: Style,
    /// How much of its ink a dimmed glyph keeps in a window, in percent.
    pub dim_opacity: u8,
    /// The English of the sentence in hand, in the band under the page.
    pub translation: Style,
    /// The line that separates that band from the page above it.
    pub pane_rule: Style,
    /// What book is open, in the frame's head.
    pub book_title: Style,
    /// The mark beside it while the voice is working.
    pub badge: Style,
    /// A key a hint names, set apart from the word for what it does.
    pub hint_key: Style,
    /// The number a dictionary's sense opens with, on the card.
    pub sense_number: Style,
    /// The row the palette would run.
    pub picked: Style,
    /// A command the reader cannot run just now.
    pub unavailable: Style,
    /// What a row says of itself, beside what it runs.
    pub doc: Style,
    /// Something the reader has just been told.
    pub toast: Style,
    /// What was refused or went wrong, where it is listed again.
    pub warning: Style,
    /// A file the Open overlay's picker lists that the reader can open.
    pub openable: Style,
    /// The frame the page is drawn inside.
    pub border: Style,
    /// What a cell nothing coloured is drawn in, if not the terminal's.
    pub ground: Option<Ground>,
}

impl Default for Theme {
    fn default() -> Self {
        Self::new()
    }
}

impl Theme {
    /// The theme the reader opens in where nothing says otherwise.
    #[must_use]
    pub const fn new() -> Self {
        builtins::DARK.theme()
    }
}

/// The theme, and the language everything is said in: what every surface
/// that draws in one or says something from the catalogue is redrawn by.
#[derive(SystemParam)]
pub struct Look<'w> {
    theme: Res<'w, Theme>,
    said_in: Res<'w, SaidIn>,
}

impl Look<'_> {
    /// Whether either moved this frame.
    pub fn is_changed(&self) -> bool {
        self.theme.is_changed() || self.said_in.is_changed()
    }

    /// The styles, as a widget is handed them.
    pub fn theme(&self) -> Theme {
        *self.theme
    }
}

/// Puts on the theme the settings name, for the reader's own styles and
/// the stock widgets' alike, whenever the setting moves.
pub fn wear_theme(
    preferences: Res<Preferences>,
    mut theme: ResMut<Theme>,
    mut stock: ResMut<UiTheme>,
) {
    if !preferences.is_changed() {
        return;
    }
    let palette = preferences.palette();
    if theme.set_if_neq(palette.theme()) || preferences.is_added() {
        *stock = palette.ui_theme();
    }
}
