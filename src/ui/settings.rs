//! What the reader has set, as the session holds it: the settings in
//! force, where a change to one is written back, and the language
//! everything is said in.

use std::path::{Path, PathBuf};

use crate::client::news::Feed;
use crate::client::settings::{Setting, Settings, ThemeName, write, write_feeds, write_shelf};
use crate::client::shelf::{Added, Shelved, Staged, keep, remove};
use crate::client::voice::VoiceKind;
use crate::common::i18n::Locale;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_window::WindowTheme;

use crate::ui::chrome::theme::Palette;

/// What the reader is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// A terminal, in its own face and colours.
    Terminal,
    /// A window of its own.
    Window,
    /// A page of a browser.
    Page,
}

/// The settings in force, the file a change to one is kept in, and the
/// directory imported dictionaries are kept in.
#[derive(Debug, Resource)]
pub struct Preferences {
    settings: Settings,
    file: Option<PathBuf>,
    dictionaries: PathBuf,
    system: Locale,
    terminal_ground: Option<String>,
    screen: Screen,
    desktop: WindowTheme,
}

impl Preferences {
    /// `settings`, kept in `file` if there is one, with imported
    /// dictionaries in `dictionaries`, `auto` meaning `system` for the
    /// language and what `terminal_ground` - `COLORFGBG` - says for the
    /// theme.
    #[must_use]
    pub const fn new(
        settings: Settings,
        file: Option<PathBuf>,
        dictionaries: PathBuf,
        system: Locale,
        terminal_ground: Option<String>,
    ) -> Self {
        Self {
            settings,
            file,
            dictionaries,
            system,
            terminal_ground,
            screen: Screen::Terminal,
            desktop: WindowTheme::Dark,
        }
    }

    /// Takes the rows and the themes as `screen` has them: but in a terminal,
    /// `auto` follows what the desktop prefers, not a terminal's ground.
    pub const fn draw_on(&mut self, screen: Screen) {
        self.screen = screen;
    }

    /// What the reader is drawn on.
    #[must_use]
    pub const fn screen(&self) -> Screen {
        self.screen
    }

    /// Whether the reader is drawn in a window of its own.
    #[must_use]
    pub const fn is_windowed(&self) -> bool {
        matches!(self.screen, Screen::Window)
    }

    /// Takes what the desktop `prefers`. The settings are marked changed
    /// only where it is news, which is why this takes the resource rather
    /// than what it holds.
    pub fn see_desktop(this: &mut ResMut<'_, Self>, prefers: WindowTheme) {
        if this.desktop != prefers {
            this.desktop = prefers;
        }
    }

    /// Where imported dictionaries are kept.
    #[must_use]
    pub fn dictionaries_dir(&self) -> &Path {
        &self.dictionaries
    }

    /// The settings themselves.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The palette the theme setting comes to.
    #[must_use]
    pub fn palette(&self) -> Palette {
        let name = match (self.screen, self.theme_in_window()) {
            (Screen::Terminal, _) => self.settings.theme,
            (_, WindowTheme::Light) => ThemeName::Light,
            (_, WindowTheme::Dark) => ThemeName::Dark,
        };
        Palette::named(name, self.terminal_ground.as_deref())
    }

    /// Light or dark, as a window draws the theme setting: `auto` is what the
    /// desktop prefers, and dark where it has said nothing.
    #[must_use]
    pub const fn theme_in_window(&self) -> WindowTheme {
        match self.settings.theme {
            ThemeName::Auto => self.desktop,
            ThemeName::Light => WindowTheme::Light,
            ThemeName::Dark => WindowTheme::Dark,
        }
    }

    /// The voice the file names, which the command line may have read
    /// over: the session's voice where there is no file.
    #[must_use]
    pub fn voice_in_file(&self) -> VoiceKind {
        self.file.as_deref().map_or(self.settings.voice, |file| {
            crate::client::settings::read(file).0.voice
        })
    }

    /// What the file is called where the reader is told of it.
    #[must_use]
    pub fn file_name(&self) -> String {
        self.file.as_ref().map_or_else(
            || crate::client::settings::CONFIG_FILE.to_owned(),
            |file| file.display().to_string(),
        )
    }

    /// The locale the language setting comes to.
    #[must_use]
    pub const fn locale(&self) -> Locale {
        self.settings.language.locale(self.system)
    }

    /// Takes `setting`, and keeps it in the file.
    ///
    /// # Errors
    ///
    /// What writing the file refused with; the setting is in force anyway.
    pub fn change(&mut self, setting: &Setting) -> Result<(), String> {
        self.settings.apply(setting);
        match &self.file {
            Some(file) => write(file, setting),
            None => Ok(()),
        }
    }
}

impl Preferences {
    /// Takes `feeds` as the news sources followed, and keeps them in the
    /// file.
    ///
    /// # Errors
    ///
    /// What writing the file refused with; the list is in force anyway.
    pub fn refeed(&mut self, feeds: Vec<Feed>) -> Result<(), String> {
        self.settings.feeds = feeds;
        match &self.file {
            Some(file) => write_feeds(file, &self.settings.feeds),
            None => Ok(()),
        }
    }

    /// Takes `rows` as the list of dictionaries, and keeps it in the file.
    ///
    /// # Errors
    ///
    /// What writing the file refused with; the list is in force anyway.
    pub fn reshelve(&mut self, rows: Vec<Shelved>) -> Result<(), String> {
        self.settings.dictionaries = rows;
        match &self.file {
            Some(file) => write_shelf(file, &self.settings.dictionaries),
            None => Ok(()),
        }
    }

    /// Takes `name` off the list, and where the list is kept in a file,
    /// deletes the dictionary's own file as well. A session keeping nothing
    /// only forgets it.
    ///
    /// # Errors
    ///
    /// What writing the file refused with.
    pub fn remove_dictionary(&mut self, name: &str) -> Result<(), String> {
        self.settings.dictionaries = remove(
            name,
            &self.settings.dictionaries,
            self.file.as_deref(),
            &self.dictionaries,
        )?;
        Ok(())
    }

    /// Keeps `staged` and lists it last, enabled and recorded as `fetched`
    /// where a fetch wrote it, unless the list as it stands now already
    /// names it. The settings are marked changed only once it is kept, which
    /// is why this takes the resource rather than what it holds.
    ///
    /// # Errors
    ///
    /// The name is listed, or the dictionary or the list cannot be
    /// written; a list that cannot be written is in force anyway.
    pub fn import_dictionary(
        this: &mut ResMut<'_, Self>,
        staged: Staged,
        fetched: Option<&str>,
    ) -> Result<Added, String> {
        let added = keep(staged, &this.settings.dictionaries)?;
        let mut rows = this.settings.dictionaries.clone();
        rows.push(added.row(fetched));
        this.reshelve(rows)?;
        Ok(added)
    }
}

/// The language everything is said in, which every surface saying
/// something from the catalogue is redrawn by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Resource)]
pub struct SaidIn(pub Locale);

/// Speaks the language the settings name, whenever it moves.
///
/// The catalogue's locale is one for the whole process, so this is where
/// it changes, and the resource's change is what the surfaces notice.
pub fn speak(preferences: Res<Preferences>, mut said_in: ResMut<SaidIn>) {
    if !preferences.is_changed() {
        return;
    }
    let locale = preferences.locale();
    if said_in.set_if_neq(SaidIn(locale)) {
        crate::common::i18n::set(locale);
    }
}
