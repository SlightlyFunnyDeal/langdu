//! The app: its plugins, the frame it spawns, and the frame loop.

use std::path::PathBuf;
use std::sync::Arc;

use crate::epub::Narrator;
use crate::reader::{Book, Reader};
use bevy_app::{App, Startup};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Entity, Query, Res};
use bevy_input_focus::directional_navigation::DirectionalNavigationPlugin;
use bevy_input_focus::tab_navigation::acquire_focus_tab_index;
use bevy_input_focus::{InputDispatchPlugin, InputFocusPlugin};
use bevy_ui::picking_backend::UiPickingSettings;
use bevy_ui::{Display, FlexDirection, Node};
use plurimus::bevy_picking::PickingSettings;
use plurimus::render::CorePlugin;
use plurimus::ui::node::NodePlugin;
use plurimus::widget::UiWidget;
use plurimus::widgets::WidgetsPlugin;

use crate::ui::book::export::Exports;
use crate::ui::book::import::Narration;
use crate::ui::book::kept::Copies;
use crate::ui::book::library::{Landing, shelved};
use crate::ui::book::opened::Opened;
use crate::ui::book::pieces::{PieceReach, Pieces, WantPiece};
use crate::ui::book::position::{Bookmarks, Shelf};
use crate::ui::book::reread::{Rebuilding, RereadFrom};
use crate::ui::book::trail::Trail;
use crate::ui::chrome::command::registry::register_commands;
use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::dictionaries::PickedFrom;
use crate::ui::chrome::find::GoToHit;
use crate::ui::chrome::guard::spawn_notice;
use crate::ui::chrome::help::Help;
use crate::ui::chrome::hints::bar::HintTargets;
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::layout::{
    BodyRect, Slot, draw_in, drawn, filling, growing, rows, spawn_frame,
};
use crate::ui::chrome::mouse::add_mouse;
use crate::ui::chrome::news::{NewsReach, add_news};
use crate::ui::chrome::open::add_open;
use crate::ui::chrome::open::clipboard::Clipboard;
use crate::ui::chrome::overlay::add_overlays;
use crate::ui::chrome::palette::Palette;
use crate::ui::chrome::palette::suggest::{Ranking, Suggestions};
use crate::ui::chrome::settings::add_settings;
use crate::ui::chrome::toast::add_toasts;
use crate::ui::queue::board::Picked;
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::queueing::AutoQueue;
use crate::ui::queue::tasks::Tasks;
use crate::ui::reading::card::Chosen;
use crate::ui::reading::marks::{Marking, PageView, highlights};
use crate::ui::reading::navigate::{Focus, Focused};
use crate::ui::reading::page::{Flow, Paged, Pages, View};
use crate::ui::reading::pictures::uncovered::Shown;
use crate::ui::reading::pictures::{CellShape, PictureSizes, Pictures, Picturing};
use crate::ui::reading::pointer::{answer_pointer, turn_on_wheel};
use crate::ui::reading::pronounce::Pronouncing;
use crate::ui::reading::saved::Saved;
use crate::ui::reading::state::Reading;
use crate::ui::reading::toc::dock::{Band, page_column};
use crate::ui::reading::translation::{PANE_ROWS, Pane, Scrolled};
use crate::ui::reading::welcome::{Equipment, welcome};
use crate::ui::settings::{Preferences, SaidIn};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use crate::ui::voice::clearing::Clearing;
use crate::ui::voice::drills::Drills;
use crate::ui::voice::following::Following;
use crate::ui::voice::playback::{ClipFinished, Player, Playing, Progress};
use crate::ui::voice::speech::Speech;
use crate::ui::voice::timeline::Spoken;
use crate::ui::voice::transport::Transport;
use crate::ui::voice::voicing::{SwitchVoice, Voicing};

mod systems;

use self::systems::{add_drawing_systems, add_input_systems, add_update_systems};

/// The two threads the app reaches through channels rather than through
/// the device each of them owns.
pub struct Threads {
    /// The voice, and the graphics device it computes on.
    pub speech: Speech,
    /// Audio out, and the sink it plays into.
    pub player: Player,
    /// What the voice thread was started from, so another can be.
    pub voicing: Voicing,
}

/// What a session is given rather than works out: what has already been
/// spoken and translated, where the books opened were left, and the
/// settings in force.
///
/// The caches and the bookmarks are directories a caller found, since a
/// library opens no file and neither does a test that names its own; the
/// rest is what a session is started with.
#[derive(Debug)]
pub struct Session {
    /// The sentences already spoken.
    pub clips: ClipCache,
    /// The sentences already translated.
    pub translations: TranslationCache,
    /// Where bookmarks are written, if they are.
    pub positions: Option<PathBuf>,
    /// The words saved before, and where they are kept.
    pub saved: Saved,
    /// The file or page the book was opened from: a file is what an
    /// export is named after, and either is what a list of books read
    /// before opens it again by. A pasted text came from nowhere.
    pub origin: Option<PathBuf>,
    /// What read the book aloud, for an export to record.
    pub narrator: Narrator,
    /// The file the book was opened from, where that file may carry its
    /// own audio for the reader to fill its cache from.
    pub narration: Option<PathBuf>,
    /// Where the dictionary, the voice and the translator were looked for,
    /// and whether each was there.
    pub equipment: Equipment,
    /// The settings in force, and where a change to one is kept.
    pub preferences: Preferences,
    /// What of the settings file did not read, to be told on the screen.
    pub unread: Vec<String>,
    /// What the news and every page are fetched through, and where what is
    /// kept of the news lives.
    pub news: NewsReach,
    /// Where copies of articles and pastes are kept.
    pub kept: Copies,
    /// What the reader is built again by when its dictionaries change.
    pub reread: RereadFrom,
    /// What a voice, the translator, the recordings and a dictionary are
    /// fetched through.
    pub pieces: PieceReach,
}

/// The app with every system and resource, drawn in cells, but no
/// terminal and no loop: what a headless test drives.
pub fn build(reader: Arc<Reader>, book: Option<Book>, threads: Threads, session: Session) -> App {
    let mut app = build_on(App::new(), reader, book, threads, session);
    app.add_plugins(NodePlugin);
    app
}

/// Every system and resource over `app`, which holds what a skin lays
/// beneath them: nothing for cells, the window's stack for a window, whose
/// time, input and upstream widgets plurimus then leaves to it.
pub fn build_on(
    app: App,
    reader: Arc<Reader>,
    book: Option<Book>,
    threads: Threads,
    mut session: Session,
) -> App {
    let mut app = framework(app);
    app.add_message::<ClipFinished>();
    app.add_message::<SwitchVoice>();
    app.add_message::<WantPiece>();
    let (bookmarks, opened, landing) = opened_at_start(book.unwrap_or_default(), &mut session);
    let mut reading = Reading::new(reader);
    if let Some(chapter) = opened.chapter() {
        reading.open_chapter(chapter);
    }
    app.insert_resource(landing);
    app.insert_resource(Shelf::scanned(&bookmarks));
    app.insert_resource(bookmarks);
    app.insert_resource(Flow::along(opened.direction()));
    app.insert_resource(opened);
    app.insert_resource(reading);
    app.insert_resource(threads.speech);
    app.insert_resource(threads.player);
    app.insert_resource(threads.voicing);
    add_session(&mut app, session);
    add_state(&mut app);
    add_chrome(&mut app);
    add_mouse(&mut app);
    app.init_resource::<HintTargets>();
    app.init_resource::<BodyRect>();
    app.init_resource::<Clipboard>();
    app.init_resource::<Pictures>();
    app.init_resource::<PictureSizes>();
    app.init_resource::<CellShape>();
    app.init_resource::<Shown>();
    app.init_resource::<Pronouncing>();
    app.add_systems(Startup, (register_commands, spawn_screen));
    add_input_systems(&mut app);
    add_update_systems(&mut app);
    add_drawing_systems(&mut app);
    app
}

/// What every session starts empty: the page and its focus, the voice's
/// progress, the queue and the tasks beside it, and the palette's state.
fn add_state(app: &mut App) {
    app.init_resource::<View>();
    app.init_resource::<Pages>();
    app.init_resource::<Focus>();
    app.init_resource::<Playing>();
    app.init_resource::<Progress>();
    app.init_resource::<Transport>();
    app.init_resource::<Drills>();
    app.init_resource::<Spoken>();
    app.init_resource::<Jobs>();
    app.init_resource::<Tasks>();
    app.init_resource::<PickedFrom>();
    app.init_resource::<Following>();
    app.init_resource::<Trail>();
    app.init_resource::<Clearing>();
    add_toasts(app);
    app.init_resource::<Chosen>();
    app.init_resource::<Picked>();
    app.init_resource::<Available>();
    app.init_resource::<Palette>();
    app.init_resource::<Suggestions>();
    app.init_resource::<Ranking>();
    app.init_resource::<Pane>();
    app.init_resource::<Scrolled>();
    app.init_resource::<crate::ui::chrome::theme::Theme>();
}

/// The book a session opens on, where it was left: what is remembered of
/// it, the book open at that chapter, and where in it the focus lands.
///
/// A landing rather than a focus: the system that settles a new chapter
/// resets it to the top, and a resumed place has to survive that.
fn opened_at_start(book: Book, session: &mut Session) -> (Bookmarks, Opened, Landing) {
    let (bookmarks, opened, left_at) = shelved(
        book,
        session.positions.take(),
        session.origin.take(),
        session.kept.as_kept(),
    );
    let landing = match left_at {
        Some(place) => Landing::At(place.offset),
        None => Landing::Nothing,
    };
    (bookmarks, opened, landing)
}

/// The overlays the chrome puts over the page, as the resources
/// that say what each is showing.
fn add_chrome(app: &mut App) {
    app.init_resource::<Help>();
    app.init_resource::<Confirm>();
    app.add_message::<GoToHit>();
    add_overlays(app);
    add_open(app);
}

/// What a session was started with, as the resources that hold it.
///
/// Apart from the rest because these are what a session is given rather
/// than what every app has: what it inherited, where it writes, what it
/// may do of its own accord, and what it was opened from.
fn add_session(app: &mut App, session: Session) {
    app.insert_resource(session.clips);
    app.insert_resource(session.translations);
    app.insert_resource(session.saved);
    app.insert_resource(session.news);
    app.insert_resource(session.kept);
    app.insert_resource(Pieces::new(session.pieces));
    add_news(app);
    app.insert_resource(AutoQueue::new(session.preferences.settings().auto_queue));
    app.insert_resource(Exports {
        narrator: session.narrator,
    });
    app.insert_resource(Narration {
        from: session.narration,
    });
    app.insert_resource(session.equipment);
    let shelf = &session.preferences.settings().dictionaries;
    app.insert_resource(Rebuilding::new(session.reread, shelf));
    add_settings(app, session.preferences, &session.unread);
}

/// The terminal framework, configured for an app that reads every arrow
/// itself: plurimus's arrow navigation is declined, since with it an arrow
/// in the question box or the settings also moves the keyboard on to
/// another widget, which the confirm box's
/// `moving_to_the_primary_and_choosing_it_does_what_was_asked` and the
/// settings' `the_models_row_writes_only_what_is_typed` fail on. A press on
/// nothing clears no focus, so a stray click never hands what is typed to
/// the reader's bindings. Its tab navigation is declined too: Tab is bound
/// where it means something, the rows of the settings and the parts of
/// the dictionary import box, and nowhere else has tab stops to move
/// between.
fn framework(mut app: App) -> App {
    app.insert_resource(PickingSettings {
        is_window_picking_enabled: false,
        ..PickingSettings::default()
    });
    // A widget is picked as a widget; a node that only lays others out is
    // nothing to the pointer.
    app.insert_resource(UiPickingSettings {
        require_markers: true,
    });
    app.add_plugins((
        CorePlugin,
        DirectionalNavigationPlugin,
        InputFocusPlugin,
        InputDispatchPlugin,
        WidgetsPlugin,
    ));
    app.add_observer(acquire_focus_tab_index);
    crate::ui::chrome::form::add_hints(&mut app);
    app
}

/// The reader in the frame's body: the page beside the contents
/// list, which docks on either side, and the translation band under both.
fn spawn_reader(commands: &mut Commands, body: Entity) {
    let reader = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                ..filling()
            },
            ChildOf(body),
        ))
        .id();
    let band = commands.spawn((Band, growing(), ChildOf(reader))).id();
    let column = commands.spawn((page_column(), ChildOf(band))).id();
    answer_pointer(&mut commands.spawn((drawn(Slot::Page), growing(), ChildOf(column))));
    turn_on_wheel(&mut commands.spawn((
        drawn(Slot::Translation),
        Node {
            display: Display::None,
            ..rows(f32::from(PANE_ROWS))
        },
        ChildOf(reader),
    )));
}

fn spawn_screen(mut commands: Commands) {
    let body = spawn_frame(&mut commands);
    spawn_reader(&mut commands, body);
    spawn_notice(&mut commands);
}

/// Draws the page, or the welcome while there is nothing to read.
fn show_page(
    focused: Focused,
    (equipment, pieces, keys): (Res<Equipment>, Res<Pieces>, Res<Keys>),
    (spoken, said_in, screen): (Res<Spoken>, Res<SaidIn>, Paged),
    (marking, mut picturing): (Marking, Picturing),
    mut slots: Query<(&Slot, &mut UiWidget)>,
) {
    if !focused.is_changed()
        && !spoken.is_changed()
        && !equipment.is_changed()
        && !said_in.is_changed()
        && !screen.is_changed()
        && !marking.is_changed()
        && !picturing.is_changed()
        && !(pieces.is_changed() && screen.page().is_none() && equipment.lacks_any())
    {
        return;
    }
    let drawn = screen.page().map(|page| {
        let view = PageView::new(
            focused.text(),
            page,
            screen.orientation(),
            highlights(&focused, &spoken, &marking, page.drawn()),
        )
        .with_tones(marking.tone_marks(focused.reading(), &page.drawn()));
        UiWidget::new(view.with_pictures(picturing.drawn(page, screen.drawn_at())))
    });
    let drawn = drawn.unwrap_or_else(|| {
        picturing.none();
        welcome(&equipment, &pieces, &keys)
    });
    draw_in(&mut slots, Slot::Page, drawn);
}
