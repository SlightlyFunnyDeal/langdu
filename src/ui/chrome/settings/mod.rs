//! The Settings overlay: every setting the file holds, one a row, each
//! written back to the file as it is changed.
//!
//! The overlay holds the keyboard as one form rather than as a widget per
//! row: a stock radio group takes all four arrows for its own, so ↑↓
//! moving between rows and ←→ between choices are the form's, and only a
//! text field is handed the keyboard, for what is typed into it.

mod form;
mod labels;
mod picker;
mod rows;
mod scroll;
mod tabs;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

use crate::client::settings::{CardReading, FaceName, Language, ThemeName};
use crate::common::keymap::Keymap;
use bevy_app::{App, Update};
use bevy_ecs::prelude::{
    Commands, Component, IntoScheduleConfigs, On, Query, Remove, Res, ResMut, Resource,
};
use bevy_ecs::system::In;
use plurimus::text::TextInput;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::form::restyle_pickers;
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::overlay::{BORDER, PADDING, Standing, centred};
use crate::ui::chrome::theme::{add_ground, wear_theme};
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::board::queued;
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::tasks::Tasks;
use crate::ui::reading::toc::dock::dock_contents;
use crate::ui::reading::toc::reword_contents;
use crate::ui::settings::{Preferences, SaidIn, Screen, speak};

use form::Changing;
pub use form::{next_choice, next_row, previous_choice, previous_row, toggle_box};
pub use picker::{OpenVoices, Picker, Sampling, VoicesRoot, pick_voice};
use picker::{
    PickVoice, follow_pick, open_voices, resume_on_close, settle_pick, show_voices, sound_samples,
    track_voices,
};
pub use rows::show_settings;
pub use tabs::{LastTab, go_to_tab, next_tab, open_dictionaries, previous_tab};
use tabs::{label_tabs, spawn_panel, spawn_tabs, tint_tabs};

/// One row of the form, in the order ↓ moves through them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Component)]
pub enum Field {
    /// Which language everything is said in.
    #[default]
    Language,
    /// Which look it is drawn in.
    Theme,
    /// Which face the window draws in; the terminal has no such row.
    Face,
    /// Which voice reads aloud, and which of its speakers: a button to the
    /// picker.
    Voice,
    /// How fast it is played, stepped rather than picked.
    Speed,
    /// Whether burn runs on the CPU.
    Cpu,
    /// Whether a reading queues the chapter after it.
    AutoQueue,
    /// Whether what is read aloud is translated as well.
    AutoTranslate,
    /// Whether the terminal is laid out for a finger.
    Touch,
    /// Whether a book's pictures are drawn.
    Pictures,
    /// Whether the voice rests on a page that is only a picture.
    PicturePause,
    /// Whether each character is coloured by its tone.
    Tones,
    /// Whether horizontal lines carry their pinyin.
    Pinyin,
    /// What the card shows of a word's reading.
    CardReading,
    /// Where the voice's models are.
    Models,
    /// Where the translator is.
    Translator,
    /// Where the dictionary is.
    Dictionary,
}

impl Field {
    /// Every row, top to bottom, each group's together.
    pub const ALL: [Self; 17] = [
        Self::Language,
        Self::Theme,
        Self::Face,
        Self::Tones,
        Self::Pinyin,
        Self::CardReading,
        Self::Pictures,
        Self::PicturePause,
        Self::Voice,
        Self::Speed,
        Self::AutoQueue,
        Self::AutoTranslate,
        Self::Touch,
        Self::Cpu,
        Self::Models,
        Self::Translator,
        Self::Dictionary,
    ];

    /// The heading it stands under.
    pub const fn group(self) -> Group {
        match self {
            Self::Language
            | Self::Theme
            | Self::Face
            | Self::Tones
            | Self::Pinyin
            | Self::CardReading
            | Self::Pictures
            | Self::PicturePause => Group::Reading,
            Self::Voice | Self::Speed | Self::AutoQueue | Self::AutoTranslate => Group::Voice,
            Self::Touch | Self::Cpu => Group::Device,
            Self::Models | Self::Translator | Self::Dictionary => Group::Files,
        }
    }

    /// How many choices it offers, for a row picked from a few.
    const fn choices(self) -> Option<usize> {
        match self {
            Self::Language => Some(Language::ALL.len()),
            Self::Theme => Some(ThemeName::ALL.len()),
            Self::Face => Some(FaceName::ALL.len()),
            Self::CardReading => Some(CardReading::ALL.len()),
            _ => None,
        }
    }

    /// Whether it is typed into.
    const fn is_typed(self) -> bool {
        matches!(self, Self::Models | Self::Dictionary | Self::Translator)
    }

    /// Whether what it sets is only read when the reader starts.
    const fn is_read_at_start(self) -> bool {
        !matches!(
            self,
            Self::Language
                | Self::Theme
                | Self::Face
                | Self::Voice
                | Self::Speed
                | Self::AutoQueue
                | Self::AutoTranslate
                | Self::Touch
                | Self::Pictures
                | Self::PicturePause
                | Self::Tones
                | Self::Pinyin
                | Self::CardReading
        )
    }

    /// Whether it sets anything on `screen`: only a window has a face to
    /// pick, and a page has one processor, no translator and no files.
    const fn is_on(self, screen: Screen) -> bool {
        match self {
            Self::Face => matches!(screen, Screen::Window),
            Self::Cpu
            | Self::AutoTranslate
            | Self::Models
            | Self::Translator
            | Self::Dictionary => !matches!(screen, Screen::Page),
            _ => true,
        }
    }

    /// The rows a form shows on `screen`, top to bottom.
    fn shown(screen: Screen) -> impl Iterator<Item = Self> {
        (Self::ALL.into_iter()).filter(move |field| field.is_on(screen))
    }

    /// The row `by` rows on, kept to the rows shown.
    fn moved(self, by: isize, screen: Screen) -> Self {
        let at = Self::shown(screen)
            .position(|field| field == self)
            .unwrap_or(0);
        let last = Self::shown(screen).count().saturating_sub(1);
        (Self::shown(screen).nth(at.saturating_add_signed(by).min(last))).unwrap_or(self)
    }
}

/// A heading the form's rows stand under, which the cursor passes over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Component)]
pub enum Group {
    /// How the page is drawn and read.
    Reading,
    /// Who reads aloud, and how.
    Voice,
    /// What the reader runs on.
    Device,
    /// Where what it reads from is kept, read at the next start.
    Files,
}

/// Which row the form is on, and the first line drawn when its rows
/// overflow the box.
#[derive(Debug, Default, Resource)]
pub struct Form {
    at: Field,
    top: usize,
}

/// How wide the overlay is, tabs and box: the widest settings row, the CPU
/// one, with its border and a cell either side. One size for every tab,
/// so switching never moves the box; a smaller body cuts it down.
const OVERLAY_COLS: u16 = 68;

/// How wide a row is: the overlay inside its border and padding.
const ROW_CELLS: u16 = OVERLAY_COLS - 2 * (BORDER + PADDING);

/// How tall: the tabs' two rows above the box, then the box.
const OVERLAY_ROWS: u16 = 16;

/// The overlay's root.
#[derive(Debug, Component, Default)]
pub struct SettingsRoot;

/// The form inside it, which holds the keyboard for every row but a typed
/// one.
#[derive(Debug, Component)]
pub struct SettingsForm;

/// The settings in force and what is drawn from them: the keys, the
/// theme, the language, and the overlay they are changed in. What of the
/// file and its `[keys]` did not read is told as the session opens.
pub fn add_settings(app: &mut App, preferences: Preferences, unread: &[String]) {
    let (keymap, remarks) = Keymap::with_overrides(&preferences.settings().keys);
    let mut toasts = app.world_mut().get_resource_or_init::<Toasts>();
    for why in unread
        .iter()
        .cloned()
        .chain(remarks.iter().map(|remark| remark.message().into_owned()))
    {
        toasts.warn(why);
    }
    app.insert_resource(SaidIn(preferences.locale()));
    app.insert_resource(Keys(keymap));
    app.insert_resource(preferences);
    app.init_resource::<Form>();
    app.init_resource::<LastTab>();
    app.init_resource::<Picker>();
    app.init_resource::<Sampling>();
    app.add_message::<OpenVoices>();
    app.add_message::<PickVoice>();
    app.add_observer(commit_on_close);
    app.add_observer(resume_on_close);
    add_ground(app);
    app.add_systems(
        Update,
        (
            (speak, (wear_theme, restyle_pickers).chain()),
            (
                (show_settings, scroll::scroll_settings).chain(),
                label_tabs,
                tint_tabs,
                reword_contents,
                open_voices,
                (track_voices, settle_pick).chain(),
                show_voices,
                follow_pick,
                sound_samples,
            )
                // The last of the frame's own systems: a book opened by one
                // of them closes the overlay, whose rows are then gone before
                // anything is put on them.
                .after(dock_contents),
        )
            .chain(),
    );
}

/// Opens the settings over the page on their first row, which is where
/// the keyboard the form is handed rests.
pub fn open_settings(
    _: In<Args>,
    mut standing: Standing<SettingsRoot>,
    (preferences, mut form, last): (Res<Preferences>, ResMut<Form>, Res<LastTab>),
    (jobs, tasks): (Res<Jobs>, Res<Tasks>),
    mut commands: Commands,
) -> Outcome {
    let opened = standing.open_parts(
        &mut commands,
        Cow::Borrowed(""),
        centred(OVERLAY_COLS, OVERLAY_ROWS),
    );
    if let Some(parts) = opened {
        let area = spawn_tabs(
            &mut commands,
            parts,
            (last.0, preferences.screen()),
            queued(&tasks, &jobs),
        );
        spawn_panel(&mut commands, area, last.0, (&preferences, &mut form));
    }
    Outcome::Done
}

/// Keeps what was typed into any row as the overlay closes, the way
/// leaving the row does. The rows are despawned only after this has run.
fn commit_on_close(
    _: On<Remove<SettingsRoot>>,
    typed: Query<(&Field, &TextInput)>,
    mut changing: Changing,
) {
    changing.commit_typed(&typed);
}
