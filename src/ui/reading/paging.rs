//! Which page is on screen, and what a paging key turns.
//!
//! Apart from the focus that moves within a page: turning is what the view
//! shows, and what is drawn over the page is nearer to the reader than the
//! page under it, so a paging key reaches those first. The order is the
//! definition, then a translation too long for its band, then the page -
//! nearest first, each of them a way of asking for more of what is on
//! screen.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Query, Res, ResMut};
use bevy_ecs::system::{In, SystemParam};

use crate::common::command::{Args, Outcome};
use crate::ui::book::library::Library;
use crate::ui::chrome::layout::BodyRect;
use crate::ui::reading::layout::Page;
use crate::ui::reading::navigate::{Focus, word_starting_in};
use crate::ui::reading::page::{Pages, View};
use crate::ui::reading::popup::Popup;
use crate::ui::reading::state::Reading;
use crate::ui::reading::translation::{Pane, Scrolled};
use crate::ui::settings::Preferences;
use crate::ui::voice::transport::Transport;
use rust_i18n::t;

/// What a paging key acts on, which is the definition when one is open.
#[derive(SystemParam)]
pub struct Paging<'w, 's> {
    pages: Res<'w, Pages>,
    view: ResMut<'w, View>,
    focus: ResMut<'w, Focus>,
    popups: Query<'w, 's, &'static mut Popup>,
    pane: Res<'w, Pane>,
    scrolled: ResMut<'w, Scrolled>,
    body: Res<'w, BodyRect>,
}

impl Paging<'_, '_> {
    /// Turns one page, or scrolls the definition or the long translation
    /// being read instead: either way the key is asking for more of what is
    /// on screen, and those are nearer than the page.
    fn turn(&mut self, library: &mut Library, forward: bool) -> Outcome {
        if let Ok(mut popup) = self.popups.single_mut() {
            popup.scroll(self.body.0.height, forward);
            return Outcome::Done;
        }
        if self.pane.is_open() && self.scrolled.is_scrollable() {
            self.scrolled.scroll(forward);
            return Outcome::Done;
        }
        let wanted = self.pages.beside(self.view.index(), forward);
        // Off either end of the chapter is the chapter beside it, so a
        // book reads as one run of pages rather than as its parts.
        let Some(turned) = wanted else {
            return library.cross(forward);
        };
        self.show(library.reading(), turned);
        Outcome::Done
    }

    /// Shows a page, and takes the focus with it.
    ///
    /// The focus is what the page follows, so leaving it behind on the
    /// page before would turn straight back on the reader's next keypress.
    fn show(&mut self, reading: &Reading, page: usize) {
        self.view.turn_to(page);
        if let Some(shown) = self.pages.get(page)
            && let Some(first) = first_word(reading, shown)
        {
            self.focus.move_to(first);
        }
    }
}

/// Turns to the next page, or into the next chapter.
pub fn turn_to_next_page(_: In<Args>, mut paging: Paging, mut library: Library) -> Outcome {
    paging.turn(&mut library, true)
}

/// Turns back a page, or into the chapter before.
pub fn turn_to_previous_page(_: In<Args>, mut paging: Paging, mut library: Library) -> Outcome {
    paging.turn(&mut library, false)
}

/// Turns to the page asked for, counted from one as the hint row counts.
pub fn go_to_page(In(args): In<Args>, mut paging: Paging, reading: Res<Reading>) -> Outcome {
    let count = paging.pages.count();
    let Some(written) = args.positional(0) else {
        return Outcome::refused(if count == 1 {
            t!("page.which.one", count = count)
        } else {
            t!("page.which.other", count = count)
        });
    };
    let Ok(numbered) = written.parse::<usize>() else {
        return Outcome::refused(t!("page.not-a-number", written = written));
    };
    if numbered < 1 || numbered > count {
        return Outcome::refused(if count == 1 {
            t!("page.no-such.one", page = numbered, count = count)
        } else {
            t!("page.no-such.other", page = numbered, count = count)
        });
    }
    paging.show(&reading, numbered - 1);
    Outcome::Done
}

/// The first word of `page` a focus may rest on.
pub fn first_word(reading: &Reading, page: &Page) -> Option<usize> {
    page.units
        .iter()
        .find_map(|unit| word_starting_in(reading, unit))
}

/// Keeps the page on screen the one the focused word is on, or the
/// chapter's first page as it opens with the focus on its first word: pages
/// before that word's hold none, such as a picture the chapter opens on.
///
/// While the voice reads, that is only where it rests on the picture, and
/// only as it arrives: its own following turns the page to the word it
/// reaches, and would take a page it did not turn for the reader's.
pub fn follow_focus(
    (reading, focus): (Res<Reading>, Res<Focus>),
    (transport, preferences): (Res<Transport>, Res<Preferences>),
    mut view: ResMut<View>,
    pages: Res<Pages>,
) {
    if !focus.is_changed() && !pages.is_changed() && !reading.is_changed() {
        return;
    }
    let Some(span) = focus.span(&reading) else {
        return;
    };
    let is_rested_on = preferences.settings().picture_pause && transport.is_awaiting_pictures();
    let at_start = reading.is_changed()
        && focus.index() == Some(0)
        && (!transport.is_reading() || is_rested_on);
    let page = if at_start {
        Some(0)
    } else {
        pages.holding(span.start)
    };
    if let Some(page) = page
        && page != view.index()
    {
        view.turn_to(page);
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;

    use crate::ui::reading::page::Pages;
    use crate::ui::test_harness::{
        focused_span, headless_app, page_index, read_text, run_command, said,
    };

    /// Prose that runs past one page of the 80x24 test screen, so that
    /// there is a second page to be asked for.
    fn several_pages() -> String {
        "今天天氣很好。你好世界。我們去公園走走。這本書很有意思。".repeat(30)
    }

    fn paged() -> App {
        let mut app = headless_app();
        read_text(&mut app, &several_pages());
        assert!(
            app.world().resource::<Pages>().count() > 1,
            "the fixture fits one page"
        );
        app
    }

    #[test]
    fn a_page_asked_for_by_number_is_the_one_shown() {
        let mut app = paged();

        run_command(&mut app, "page-go 2");

        assert_eq!(page_index(&app), 1, "counted from one, shown from zero");
        assert_eq!(said(&app), None);
    }

    /// The focus goes with it, since the page follows the focus: left
    /// behind, it would turn straight back on the next keypress.
    #[test]
    fn jumping_to_a_page_takes_the_focus_with_it() {
        let mut app = paged();
        let opening = focused_span(&app);

        run_command(&mut app, "page-go 2");

        assert_ne!(focused_span(&app), opening);
        assert_eq!(page_index(&app), 1, "the page turned back");
    }

    #[test]
    fn a_page_there_is_none_of_is_refused_with_how_many_there_are() {
        let mut app = paged();
        let count = app.world().resource::<Pages>().count();

        run_command(&mut app, "page-go 99");

        assert_eq!(
            said(&app),
            Some(format!("沒有第 99 頁，共 {count} 頁").as_str())
        );
        assert_eq!(page_index(&app), 0);
    }

    #[test]
    fn what_is_not_a_page_number_is_refused_as_such() {
        let mut app = paged();

        run_command(&mut app, "page-go 尾");

        assert_eq!(said(&app), Some("不是頁碼：尾"));
    }
}
