//! What each command actually does here.
//!
//! The vocabulary is shared; what a name means in this frontend is not, so
//! the pairing is a table of its own, keyed by the name every frontend
//! knows the command by. A one-shot system rather than a plain function,
//! so an implementation takes the system parameters it needs instead of an
//! exclusive world; the registration is deferred because a `SystemId`
//! cannot exist before the world does, while the table naming it is
//! static.

use crate::common::command::{Args, Outcome, other};
use bevy_ecs::prelude::World;
use bevy_ecs::system::{In, SystemId};

use crate::ui::book::{export, fetch, library, pieces};
use crate::ui::chrome::{
    confirm, dictionaries, drawer, find, help, links, news, open, overlay, palette, settings,
    sheet, words,
};
use crate::ui::queue::orders;
use crate::ui::quit;
use crate::ui::reading::{
    line, navigate, page, paging, parts, popup, pronounce, saved, stride, toc, tones, translation,
};
use crate::ui::voice::{clearing, discard, drills, speed, transport};

/// How a command's system is put into the world.
pub type Action = fn(&mut World) -> SystemId<In<Args>, Outcome>;

/// Every command's system, by the name the shared table calls it.
pub static ACTIONS: &[(&str, Action)] = &[
    (other::PALETTE_OPEN.name, |world| {
        world.register_system(palette::open_palette)
    }),
    (other::HELP_OPEN.name, |world| {
        world.register_system(help::open_help)
    }),
    (other::SHEET_OPEN.name, |world| {
        world.register_system(sheet::open_sheet)
    }),
    ("playback-toggle", |world| {
        world.register_system(transport::toggle_playback)
    }),
    ("sentence-replay", |world| {
        world.register_system(transport::replay_sentence)
    }),
    ("sentence-loop", |world| {
        world.register_system(drills::toggle_loop)
    }),
    ("sentence-shadow", |world| {
        world.register_system(drills::toggle_shadow)
    }),
    ("dictionary-toggle", |world| {
        world.register_system(popup::toggle_popup)
    }),
    ("dictionary-close", |world| {
        world.register_system(popup::close_popup)
    }),
    ("focus-part", |world| {
        world.register_system(parts::step_part)
    }),
    ("dictionary-next", |world| {
        world.register_system(popup::next_dictionary)
    }),
    ("dictionary-previous", |world| {
        world.register_system(popup::previous_dictionary)
    }),
    ("page-next", |world| {
        world.register_system(paging::turn_to_next_page)
    }),
    ("page-previous", |world| {
        world.register_system(paging::turn_to_previous_page)
    }),
    ("translation-toggle", |world| {
        world.register_system(translation::toggle_pane)
    }),
    ("contents-toggle", |world| {
        world.register_system(toc::toggle_contents)
    }),
    ("contents-close", |world| {
        world.register_system(toc::close_contents)
    }),
    ("chapter-next", |world| {
        world.register_system(library::next_chapter)
    }),
    ("chapter-previous", |world| {
        world.register_system(library::previous_chapter)
    }),
    ("page-go", |world| world.register_system(paging::go_to_page)),
    ("sentence-next", |world| {
        world.register_system(transport::seek_to_next_sentence)
    }),
    ("sentence-previous", |world| {
        world.register_system(transport::seek_to_previous_sentence)
    }),
    ("focus-move", |world| {
        world.register_system(navigate::move_focus)
    }),
    ("focus-stride", |world| {
        world.register_system(stride::stride_focus)
    }),
    ("chapter-move", |world| {
        world.register_system(stride::move_chapter)
    }),
    ("line-start", |world| {
        world.register_system(line::focus_line_edge::<false>)
    }),
    ("line-end", |world| {
        world.register_system(line::focus_line_edge::<true>)
    }),
    ("orientation-toggle", |world| {
        world.register_system(page::toggle_orientation)
    }),
    ("tones-toggle", |world| {
        world.register_system(tones::toggle_tones)
    }),
    ("pinyin-toggle", |world| {
        world.register_system(tones::toggle_pinyin)
    }),
    ("card-reading-next", |world| {
        world.register_system(tones::step_card_reading)
    }),
    ("book-open", |world| {
        world.register_system(open::open_file_box)
    }),
    ("page-open", |world| {
        world.register_system(open::open_page_box)
    }),
    ("paste-open", |world| {
        world.register_system(open::open_paste_box)
    }),
    ("recent-open", |world| {
        world.register_system(open::open_recent_box)
    }),
    ("import-load", |world| {
        world.register_system(open::load_import)
    }),
    ("import-cancel", |world| {
        world.register_system(overlay::close_overlay)
    }),
    ("respeak", |world| {
        world.register_system(discard::respeak_sentence)
    }),
    ("cache-clear", |world| {
        world.register_system(clearing::clear_cache)
    }),
    (other::FETCH.name, |world| {
        world.register_system(pieces::fetch_piece)
    }),
    ("settings-open", |world| {
        world.register_system(settings::open_settings)
    }),
    ("queue-chapter", |world| {
        world.register_system(orders::queue_chapter)
    }),
    ("export", |world| world.register_system(export::export_book)),
    ("url-open", |world| world.register_system(fetch::open_url)),
    ("clipboard-open", |world| {
        world.register_system(open::clipboard::open_clipboard)
    }),
    ("translate-chapter", |world| {
        world.register_system(orders::translate_chapter)
    }),
    ("queue-book", |world| {
        world.register_system(orders::queue_book)
    }),
    ("retranslate", |world| {
        world.register_system(translation::retranslate_sentence)
    }),
    ("translate-book", |world| {
        world.register_system(orders::translate_book)
    }),
    ("job-start", |world| {
        world.register_system(orders::start_jobs)
    }),
    ("job-pause", |world| {
        world.register_system(orders::pause_jobs)
    }),
    ("job-cancel", |world| {
        world.register_system(orders::cancel_jobs)
    }),
    ("job-move", |world| world.register_system(orders::move_jobs)),
    ("word-save", |world| world.register_system(saved::save_word)),
    ("word-speak", |world| {
        world.register_system(pronounce::speak_word)
    }),
    ("words-open", |world| {
        world.register_system(words::open_words)
    }),
    ("news-open", |world| world.register_system(news::open_news)),
    ("article-refresh", |world| {
        world.register_system(fetch::refresh_article)
    }),
    ("recent-remove", |world| {
        world.register_system(open::remove_recent)
    }),
    ("news-refresh", |world| {
        world.register_system(news::refresh_news)
    }),
    ("news-source", |world| {
        world.register_system(news::step_source)
    }),
    ("news-read", |world| world.register_system(news::read_item)),
    ("later-add", |world| world.register_system(news::save_later)),
    ("jump-back", |world| {
        world.register_system(library::jump_back)
    }),
    ("find-open", |world| world.register_system(find::open_find)),
    ("find-go", |world| world.register_system(find::go_to_hit)),
    ("links-open", |world| {
        world.register_system(links::open_links)
    }),
    ("links-read", |world| {
        world.register_system(links::read_link)
    }),
    ("links-later", |world| {
        world.register_system(links::save_link)
    }),
    ("feed-add", |world| world.register_system(news::open_add)),
    ("news-remove", |world| {
        world.register_system(news::remove_in_news)
    }),
    ("feed-remove", |world| {
        world.register_system(news::remove_feed)
    }),
    ("word-remove", |world| {
        world.register_system(words::remove_word)
    }),
    ("word-open", |world| world.register_system(words::open_word)),
    ("words-export", |world| {
        world.register_system(words::export_words)
    }),
    ("speed-slower", |world| world.register_system(speed::slower)),
    ("speed-faster", |world| world.register_system(speed::faster)),
    ("auto-queue", |world| {
        world.register_system(orders::toggle_auto_queue)
    }),
    ("auto-translate", |world| {
        world.register_system(orders::toggle_auto_translate)
    }),
    ("messages-open", |world| {
        world.register_system(drawer::open_drawer)
    }),
    ("dictionary-enable", |world| {
        world.register_system(dictionaries::toggle_dictionary)
    }),
    ("dictionary-fetch", |world| {
        world.register_system(dictionaries::fetch_dictionary)
    }),
    ("dictionary-move", |world| {
        world.register_system(dictionaries::move_dictionary)
    }),
    ("dictionary-import", |world| {
        world.register_system(dictionaries::open_import)
    }),
    ("dictionary-remove", |world| {
        world.register_system(dictionaries::remove_dictionary)
    }),
    ("overlay-close", |world| {
        world.register_system(overlay::close_overlay)
    }),
    ("list-page-down", |world| {
        world.register_system(overlay::page_down_in_list)
    }),
    ("list-page-up", |world| {
        world.register_system(overlay::page_up_in_list)
    }),
    ("list-first", |world| {
        world.register_system(overlay::first_in_list)
    }),
    ("list-last", |world| {
        world.register_system(overlay::last_in_list)
    }),
    ("list-next", |world| {
        world.register_system(overlay::next_in_list)
    }),
    ("list-previous", |world| {
        world.register_system(overlay::previous_in_list)
    }),
    ("confirm-switch", |world| {
        world.register_system(confirm::switch_answer)
    }),
    ("confirm-cancel", |world| {
        world.register_system(confirm::cancel_question)
    }),
    ("form-next", |world| {
        world.register_system(settings::next_row)
    }),
    ("tab-previous", |world| {
        world.register_system(settings::previous_tab)
    }),
    ("tab-next", |world| {
        world.register_system(settings::next_tab)
    }),
    ("tab-go", |world| world.register_system(settings::go_to_tab)),
    (other::DICTIONARIES_OPEN.name, |world| {
        world.register_system(settings::open_dictionaries)
    }),
    ("form-previous", |world| {
        world.register_system(settings::previous_row)
    }),
    ("choice-next", |world| {
        world.register_system(settings::next_choice)
    }),
    ("choice-previous", |world| {
        world.register_system(settings::previous_choice)
    }),
    ("form-toggle", |world| {
        world.register_system(settings::toggle_box)
    }),
    ("card-dictionary-pick", |world| {
        world.register_system(popup::choose_picked)
    }),
    ("voice-pick", |world| {
        world.register_system(settings::pick_voice)
    }),
    ("quit", |world| world.register_system(quit::quit)),
];

/// What runs `name` here, if anything does.
#[must_use]
pub fn action_for(name: &str) -> Option<Action> {
    ACTIONS
        .iter()
        .find_map(|(named, action)| (*named == name).then_some(*action))
}

#[cfg(test)]
mod tests {
    use crate::common::command::commands;

    use super::{ACTIONS, action_for};

    /// The vocabulary is shared and what runs it is not, so the pairing is
    /// what would silently rot: a command nothing here runs is a row the
    /// palette offers and a key that does nothing.
    #[test]
    fn every_command_has_something_here_that_runs_it() {
        for spec in commands() {
            assert!(
                action_for(spec.name).is_some(),
                "{} is a command nothing here runs",
                spec.name
            );
        }
    }

    /// And the other way, since a system paired with a name no table holds
    /// is one nothing can ask for.
    #[test]
    fn every_action_here_is_a_command_the_table_names() {
        for (name, _) in ACTIONS {
            assert!(
                commands().any(|spec| spec.name == *name),
                "{name} runs something no command names"
            );
        }
        assert_eq!(ACTIONS.len(), commands().count());
    }
}
