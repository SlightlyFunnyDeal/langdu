//! Where the reading is, which the frame's head names: the chapter, the
//! page, and which way the text runs.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::Res;
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::ui::book::opened::Opened;
use crate::ui::reading::layout::Orientation;
use crate::ui::reading::page::Paged;

/// What stands between the page and the way the text runs.
const SEPARATOR: &str = " · ";

/// The place itself.
#[derive(SystemParam)]
pub struct Status<'w, 's> {
    opened: Res<'w, Opened>,
    screen: Paged<'w, 's>,
}

impl Status<'_, '_> {
    /// Whether it moved this frame.
    pub fn is_changed(&self) -> bool {
        self.opened.is_changed() || self.screen.is_changed()
    }

    /// The place said at three lengths, the longest first: the chapter, the
    /// page and which way it runs; the chapter and the page; the page.
    /// Nothing while there is no page.
    pub fn places(&self) -> [String; 3] {
        if self.screen.pages.count() == 0 {
            return <[String; 3]>::default();
        }
        let orientation = match self.screen.orientation() {
            Orientation::Horizontal => t!("status.orientation.horizontal"),
            Orientation::Vertical => t!("status.orientation.vertical"),
        };
        let after = |chapter: &str| {
            t!(
                "status.position",
                chapter = chapter,
                page = self.screen.view.index() + 1,
                pages = self.screen.pages.count()
            )
            .into_owned()
        };
        let chaptered = after(&self.chapter());
        [
            format!("{chaptered}{SEPARATOR}{orientation}"),
            chaptered,
            after(""),
        ]
    }

    /// Which chapter of the book is open, for a book that has more than
    /// one - a pasted text is a book of one, and counting to one says
    /// nothing worth the width.
    fn chapter(&self) -> String {
        match self.opened.count() {
            0 | 1 => String::new(),
            count => t!(
                "status.chapter",
                chapter = self.opened.index() + 1,
                chapters = count
            )
            .into_owned(),
        }
    }
}
