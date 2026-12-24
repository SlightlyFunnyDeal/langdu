//! When each of the reader's systems runs: the keys before dispatch, the
//! state and the screens in `Update`, and what the layout sizes after it.

use bevy_app::{App, PostUpdate, PreUpdate, Update};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_with_component, not};
use bevy_input_focus::InputFocusSystems;
use bevy_ui::UiSystems;

use crate::ui::book::dictionary::settle_dictionary;
use crate::ui::book::export::settle_export;
use crate::ui::book::fetch::settle_fetch;
use crate::ui::book::import::{settle_import, start_import};
use crate::ui::book::library::land;
use crate::ui::book::pieces::{answer_wants, settle_pieces};
use crate::ui::book::position::remember_place;
use crate::ui::book::reread::rebuild_reader;
use crate::ui::book::trail::settle_going_back;
use crate::ui::chrome::command::state::refresh_context;
use crate::ui::chrome::confirm::show_confirm;
use crate::ui::chrome::dictionaries::{show_details, show_dictionaries};
use crate::ui::chrome::drawer::show_drawer;
use crate::ui::chrome::find::{settle_find, show_find, track_find};
use crate::ui::chrome::frame::show_frame;
use crate::ui::chrome::guard::guard_size;
use crate::ui::chrome::help::{show_help, track_help};
use crate::ui::chrome::hints::bar::size_hints;
use crate::ui::chrome::hints::show_hints;
use crate::ui::chrome::keys::{read_keys, take_keys};
use crate::ui::chrome::layout::{measure_body, place_widgets};
use crate::ui::chrome::links::show_links;
use crate::ui::chrome::news::{load_sources, settle_add, settle_news, show_news, show_sources};
use crate::ui::chrome::open::clipboard::settle_clipboard;
use crate::ui::chrome::palette::suggest::suggest;
use crate::ui::chrome::palette::track_palette;
use crate::ui::chrome::palette::view::show_palette;
use crate::ui::chrome::settings::VoicesRoot;
use crate::ui::chrome::sheet::show_sheet;
use crate::ui::chrome::toast::voice::tell_voice;
use crate::ui::chrome::toast::{show_toasts, wear_toast_theme};
use crate::ui::chrome::words::{land_on_word, show_words};
use crate::ui::queue::board::{remember_checked, rest_cursor, show_board, show_empty_board};
use crate::ui::queue::schedule::{drive_jobs, follow_reading};
use crate::ui::reading::navigate::reset_focus;
use crate::ui::reading::page::{clamp_page, repaginate};
use crate::ui::reading::paging::follow_focus;
use crate::ui::reading::pictures::{hold_pictures, take_pictures};
use crate::ui::reading::pointer::close_popup_outside;
use crate::ui::reading::popup::{show_card_list, show_popup};
use crate::ui::reading::toc::dock::dock_contents;
use crate::ui::reading::translation::{fit_pane, read_translations, show_translation};
use crate::ui::voice::feeding::{advance_reading, feed_player};
use crate::ui::voice::following::follow_voice;
use crate::ui::voice::playback::follow_player;
use crate::ui::voice::speech::collect_speech;
use crate::ui::voice::timeline::follow_words;
use crate::ui::voice::transport::reset_transport;
use crate::ui::voice::voicing::switch_voice;

use super::show_page;

/// A key runs its command before dispatch hands the press to whatever holds
/// the keyboard, which is what lets closing the overlay clear the focus in
/// time: otherwise the editor would act on the very press that closed it,
/// over the text about to be read. Opening is the mirror of that, and is
/// why the new editor is given the keyboard in `Update` rather than where
/// it is spawned: focus taken before dispatch would swallow the key that
/// asked for it.
pub(super) fn add_input_systems(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (refresh_context, read_keys)
            .chain()
            .after(bevy_input::InputSystems)
            .before(InputFocusSystems::Dispatch),
    );
}

/// Chained throughout, because the order is a dependency rather than a
/// preference: a text is laid out before the page holding the focus can be
/// found, the focus moves before the page follows it, and a screen built
/// from state still about to change draws it a frame late.
///
/// What decides the layout runs here, before it; what is sized by it runs
/// in [`add_drawing_systems`], after it.
pub(super) fn add_update_systems(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                take_keys,
                guard_size,
                close_popup_outside,
                size_hints,
                // A voice that has just arrived starts on this frame, so that
                // none is drawn offering it again.
                (answer_wants, settle_pieces, switch_voice).chain(),
            ),
            (
                collect_speech,
                settle_export,
                settle_clipboard,
                settle_fetch,
                (land_on_word, settle_going_back),
                settle_news,
                settle_add,
                settle_dictionary,
                rebuild_reader,
                start_import,
                settle_import,
                (track_find, settle_find).chain(),
                follow_player,
                advance_reading,
                reset_transport,
                follow_reading,
                // The voice picker holds the queue, so a pick is heard
                // without waiting on a pass.
                drive_jobs.run_if(not(any_with_component::<VoicesRoot>)),
                reset_focus,
                land,
            )
                .chain(),
            (track_palette, suggest, track_help, show_confirm).chain(),
            (dock_contents, fit_pane),
        )
            .chain(),
    );
}

/// After the layout, so the page is laid out over the rect its node was
/// given this frame rather than the last one, and everything drawn from
/// the pages is drawn from those.
pub(super) fn add_drawing_systems(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            (place_widgets, measure_body),
            (
                hold_pictures,
                take_pictures,
                repaginate,
                clamp_page,
                follow_focus,
                // After the pages, which say what picture a sentence is
                // followed by, and before what marks and turns to it.
                feed_player,
                follow_words,
                follow_voice,
                read_translations,
            )
                .chain(),
            (
                show_frame,
                show_page,
                // A check is remembered before the rows are rebuilt and the
                // cursor put back after: the sync points are the point.
                (remember_checked, show_board, rest_cursor).chain(),
                show_empty_board,
                show_hints,
                show_translation,
                ((tell_voice, show_toasts).chain(), wear_toast_theme),
                show_popup,
                show_card_list,
                show_palette,
                show_help,
                show_drawer,
                show_sheet,
                (show_dictionaries, show_details).chain(),
                show_words,
                show_news,
                (load_sources, show_sources).chain(),
                show_links,
                show_find,
                remember_place,
            ),
        )
            .chain()
            .after(UiSystems::PostLayout),
    );
}
