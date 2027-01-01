//! The box a dictionary is imported in, and the import it starts.

use std::path::{Path, PathBuf};

use crate::client::fixtures::temp_dir;
use crate::client::settings::{Settings, read};
use crate::client::shelf::{Shelved, Staged, stage};
use crate::common::i18n::Locale;
use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::widgets::file_picker;

use super::{ImportName, ImportRoot, import_chosen};
use crate::ui::book::dictionary::ImportingDictionary;
use crate::ui::chrome::dictionaries::DictionariesRoot;
use crate::ui::chrome::dictionaries::tests::{opened_with, shelf};
use crate::ui::chrome::keys::Holder;
use crate::ui::queue::tasks::{Task, Tasks};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    holder, is_open, run_command, said, settle, touched, typed, until_gone,
};
use plurimus::testing::{character, press_key, send_paste};

/// What the scratch DSL calls itself.
const TITLE: &str = "銀行詞典";

/// A reader over the fixture dictionaries listed as `listed`, keeping its
/// settings and dictionaries in a scratch directory, a DSL of one word
/// beside them, and the list open.
struct Scratch {
    app: App,
    dsl: PathBuf,
    config: PathBuf,
    dictionaries: PathBuf,
}

impl Scratch {
    fn new(name: &str, listed: Vec<Shelved>) -> Self {
        let dir = temp_dir(name);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let dsl = dir.join("bank.dsl");
        std::fs::write(
            &dsl,
            format!("#NAME \"{TITLE}\"\n銀行家\n\t[m1]banker[/m]\n"),
        )
        .expect("written");
        let config = dir.join("config.toml");
        let dictionaries = dir.join("dictionaries");
        let settings = Settings {
            dictionaries: listed,
            ..crate::ui::test_harness::fixture_settings()
        };
        let preferences = Preferences::new(
            settings,
            Some(config.clone()),
            dictionaries.clone(),
            Locale::ZhHant,
            None,
        );
        Self {
            app: opened_with(preferences),
            dsl,
            config,
            dictionaries,
        }
    }

    fn cedict_alone(name: &str) -> Self {
        Self::new(name, vec![Shelved::cedict(true)])
    }

    /// One whose list holds the name the scratch DSL calls itself.
    fn title_taken(name: &str) -> Self {
        let taken = Shelved {
            name: TITLE.to_owned(),
            file: Some("elsewhere.ldict".to_owned()),
            is_enabled: true,
            fetched: None,
        };
        Self::new(name, vec![Shelved::cedict(true), taken])
    }

    /// The scratch DSL, compiled and staged as the thread would.
    fn staged(&self) -> Result<Staged, String> {
        stage(std::slice::from_ref(&self.dsl), None, &self.dictionaries)
    }

    /// An import of the scratch DSL standing in flight, answered by
    /// whatever the returned end sends.
    fn standing(
        &mut self,
    ) -> (
        std::sync::mpsc::Sender<Result<Staged, String>>,
        crate::ui::queue::tasks::TaskId,
    ) {
        let world = self.app.world_mut();
        let mut tasks = world.resource_mut::<Tasks>();
        let (importing, says, task) = ImportingDictionary::standing(self.dsl.clone(), &mut tasks);
        world.insert_resource(importing);
        (says, task)
    }
}

/// Opens the box from the list, as `a` does.
fn open_box(app: &mut App) {
    press_key(app, character('a'));
    settle(app);
}

/// Chooses `file` in the box's picker: its whole path typed, and Enter.
fn choose(app: &mut App, file: &Path) {
    send_paste(app, &file.display().to_string());
    press_key(app, Key::Enter);
}

fn settled(app: &mut App) {
    until_gone::<ImportingDictionary>(app);
}

fn kept_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, Iterator::count)
}

#[test]
fn a_opens_the_box_over_the_list_and_escape_goes_back_to_it() {
    let mut scratch = Scratch::cedict_alone("import-box");
    let app = &mut scratch.app;
    open_box(app);
    assert!(is_open::<ImportRoot>(app));
    assert_eq!(holder(app), Holder::DictionaryImport);
    assert_eq!(typed::<file_picker::Field>(app), "", "a was typed into it");

    press_key(app, Key::Escape);
    settle(app);
    assert!(!is_open::<ImportRoot>(app));
    assert!(is_open::<DictionariesRoot>(app));
    assert_eq!(holder(app), Holder::Dictionaries);
}

#[test]
fn tab_moves_between_the_name_and_the_file() {
    let mut scratch = Scratch::cedict_alone("import-tab");
    let app = &mut scratch.app;
    open_box(app);
    press_key(app, Key::Tab);
    press_key(app, character('x'));
    press_key(app, Key::Tab);
    press_key(app, character('y'));

    assert_eq!(typed::<ImportName>(app), "x");
    assert_eq!(typed::<file_picker::Field>(app), "y");
}

/// The file chosen goes in the jobs, the box closes on the list,
/// and once compiled the dictionary is kept, listed last and enabled, in
/// the file too, and said.
#[test]
fn a_dictionary_chosen_is_imported_kept_and_listed() {
    let mut scratch = Scratch::cedict_alone("import-kept");
    let app = &mut scratch.app;
    open_box(app);
    choose(app, &scratch.dsl);
    assert!(!is_open::<ImportRoot>(app), "the box stayed");
    assert!(is_open::<DictionariesRoot>(app));
    let kinds: Vec<String> = app
        .world()
        .resource::<Tasks>()
        .rows()
        .map(Task::kind_label)
        .collect();
    assert_eq!(kinds, ["詞典"]);

    settled(app);
    let row = shelf(app).pop().expect("a row");
    assert_eq!(row.name, TITLE);
    assert!(row.is_enabled);
    assert_eq!(kept_files(&scratch.dictionaries), 1);
    let (settings, _) = read(&scratch.config);
    assert_eq!(settings.dictionaries, shelf(app));
    let journal = (app.world())
        .resource::<crate::ui::chrome::toast::Toasts>()
        .journal();
    assert!(
        journal.iter().any(|said| said.text.contains(TITLE)),
        "{journal:?}"
    );
}

#[test]
fn a_name_typed_is_what_it_is_called() {
    let mut scratch = Scratch::cedict_alone("import-named");
    let app = &mut scratch.app;
    open_box(app);
    press_key(app, Key::Tab);
    send_paste(app, "銀行");
    press_key(app, Key::Tab);
    choose(app, &scratch.dsl);
    settled(app);

    assert_eq!(
        shelf(app).pop().map(|row| row.name).as_deref(),
        Some("銀行")
    );
}

/// A name typed that the list holds is refused before anything starts,
/// the box left standing to change it in.
#[test]
fn a_name_typed_that_is_listed_is_refused_at_once() {
    let mut scratch = Scratch::cedict_alone("import-typed-taken");
    let app = &mut scratch.app;
    open_box(app);
    press_key(app, Key::Tab);
    send_paste(app, "CC-CEDICT");
    press_key(app, Key::Tab);
    choose(app, &scratch.dsl);

    assert!(is_open::<ImportRoot>(app), "the box closed");
    assert!(!app.world().contains_resource::<ImportingDictionary>());
    assert!(said(app).unwrap_or_default().contains("CC-CEDICT"));
}

/// A dictionary's own name is only known once it is compiled, so one the
/// list holds fails then, and nothing is kept.
#[test]
fn a_dictionary_whose_own_name_is_listed_keeps_nothing() {
    let mut scratch = Scratch::title_taken("import-own-taken");
    let app = &mut scratch.app;
    open_box(app);
    choose(app, &scratch.dsl);
    settled(app);

    assert_eq!(shelf(app).len(), 2);
    assert_eq!(kept_files(&scratch.dictionaries), 0);
    assert!(said(app).unwrap_or_default().contains(TITLE));
}

/// The settings are not marked changed by an import refused, which would
/// have all that follows them do a frame's work for nothing.
#[test]
fn an_import_refused_leaves_the_settings_unchanged() {
    let mut scratch = Scratch::title_taken("import-unchanged");
    let (says, _) = scratch.standing();
    let staged = scratch.staged();
    let app = &mut scratch.app;
    settle(app);
    let before = touched::<Preferences>(app);

    let _ = says.send(staged);
    settled(app);

    assert!(said(app).unwrap_or_default().contains(TITLE));
    assert_eq!(
        touched::<Preferences>(app),
        before,
        "a refusal marked the settings"
    );
}

/// The list is kept as it stands when the import answers, not as it stood
/// when it started: a dictionary disabled meanwhile stays disabled.
#[test]
fn a_change_to_the_list_while_importing_is_kept() {
    let mut scratch = Scratch::cedict_alone("import-meanwhile");
    let (says, _) = scratch.standing();
    let staged = scratch.staged();
    let app = &mut scratch.app;
    settle(app);

    press_key(app, character(' '));
    assert!(!shelf(app)[0].is_enabled, "space did not disable CC-CEDICT");
    let _ = says.send(staged);
    settled(app);

    let rows = shelf(app);
    assert!(!rows[0].is_enabled, "the import undid the change");
    assert_eq!(rows[1].name, TITLE);
    assert_eq!(read(&scratch.config).0.dictionaries, rows);
}

#[test]
fn a_cancelled_import_keeps_nothing_though_it_answers() {
    let mut scratch = Scratch::cedict_alone("import-cancelled");
    let (says, task) = scratch.standing();
    let _ = says.send(scratch.staged());
    assert_eq!(kept_files(&scratch.dictionaries), 1, "nothing was staged");
    let app = &mut scratch.app;
    app.world_mut().resource_mut::<Tasks>().cancel(task);
    settled(app);

    assert_eq!(shelf(app), [Shelved::cedict(true)]);
    assert_eq!(kept_files(&scratch.dictionaries), 0);
}

#[test]
fn a_second_import_waits_for_the_first() {
    let mut scratch = Scratch::cedict_alone("import-second");
    let (_says, _) = scratch.standing();
    let app = &mut scratch.app;
    open_box(app);
    choose(app, &scratch.dsl);

    assert!(is_open::<ImportRoot>(app), "the box closed");
    assert_eq!(app.world().resource::<Tasks>().rows().count(), 1);
    assert!(said(app).is_some_and(|told| told.contains("正在匯入")));
}

/// From the palette the box opens over whatever holds the keyboard, the
/// page here, and imports as it does over the list.
#[test]
fn the_palette_opens_the_box_over_the_page() {
    let mut scratch = Scratch::cedict_alone("import-palette");
    let app = &mut scratch.app;
    press_key(app, Key::Escape);
    settle(app);
    assert_eq!(holder(app), Holder::Reader);

    run_command(app, "dictionary-import");
    settle(app);
    assert_eq!(holder(app), Holder::DictionaryImport);
    choose(app, &scratch.dsl);
    settled(app);

    assert!(!is_open::<ImportRoot>(app));
    assert!(!is_open::<DictionariesRoot>(app));
    assert_eq!(shelf(app).pop().map(|row| row.name).as_deref(), Some(TITLE));
}

/// A page's chooser hands over every file at once, with no box and no name:
/// they are imported as one, and a second import waits for the first.
#[test]
fn files_chosen_in_a_browser_are_imported_together() {
    let mut scratch = Scratch::cedict_alone("import-chosen");
    let files = vec![scratch.dsl.clone()];
    let world = scratch.app.world_mut();
    let choose = |world: &mut bevy_ecs::prelude::World| {
        world
            .run_system_cached_with(import_chosen, files.clone())
            .expect("it runs");
    };

    choose(world);
    choose(world);
    settled(&mut scratch.app);

    let listed: Vec<String> = (shelf(&scratch.app).into_iter())
        .map(|row| row.name)
        .collect();
    assert_eq!(listed, ["CC-CEDICT", TITLE]);
    let tasks = scratch.app.world().resource::<Tasks>();
    assert_eq!(tasks.rows().count(), 1);
}
