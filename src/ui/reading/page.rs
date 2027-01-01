//! The page on screen: what is laid out, what is drawn, and which page of
//! the text it is.

use crate::reader::PageDirection;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Query, Ref, Res, ResMut, Resource};
use bevy_ecs::system::In;
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::widget::UiArea;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::layout::{Slot, fixed, placement};
use crate::ui::reading::layout::{Grouped, Laid, Orientation, Page, glyphs};
use crate::ui::reading::navigate::word_starting_in;
use crate::ui::reading::pictures::{CellShape, PictureSizes};
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;

/// Which page is on screen, counted from zero.
///
/// Apart from [`Flow`] deliberately: which page is being looked at is not
/// something the layout depends on, and holding the two together would lay
/// the whole text out again every time a page was turned.
#[derive(Debug, Default, Resource)]
pub struct View {
    index: usize,
}

impl View {
    /// Which page is on screen.
    pub const fn index(&self) -> usize {
        self.index
    }

    /// Shows the page at `index`.
    pub const fn turn_to(&mut self, index: usize) {
        self.index = index;
    }
}

/// Which way the text runs, which is what it is laid out against.
#[derive(Debug, Default, Resource)]
pub struct Flow(Orientation);

impl Flow {
    /// The way a book set in `direction` runs: a right-to-left spine is a
    /// vertically set book, which is what its columns say.
    #[must_use]
    pub const fn along(direction: PageDirection) -> Self {
        Self(match direction {
            PageDirection::LeftToRight => Orientation::Horizontal,
            PageDirection::RightToLeft => Orientation::Vertical,
        })
    }

    /// The direction itself.
    pub const fn orientation(&self) -> Orientation {
        self.0
    }
}

/// The pages the text is laid out over, as the current size and orientation
/// divide it.
#[derive(Debug, Default, Resource)]
pub struct Pages {
    laid: Vec<Page>,
    /// The text they lay out, as far as no area comes into it.
    grouped: Grouped,
    /// The area and the flow they were laid out for, and whether with
    /// pinyin, which only horizontal text carries.
    laid_for: (Rect, Orientation, bool),
}

impl Pages {
    /// The page at `index`.
    pub fn get(&self, index: usize) -> Option<&Page> {
        self.laid.get(index)
    }

    /// How many there are.
    pub const fn count(&self) -> usize {
        self.laid.len()
    }

    /// The page beside the one at `at`, on or back, if the chapter has one.
    pub fn beside(&self, at: usize, onward: bool) -> Option<usize> {
        if onward {
            at.checked_add(1).filter(|next| *next < self.count())
        } else {
            at.checked_sub(1)
        }
    }

    /// Which page draws `byte`.
    pub fn holding(&self, byte: usize) -> Option<usize> {
        let from = self
            .laid
            .partition_point(|page| page.units.last().is_some_and(|unit| unit.span.end <= byte));
        self.laid.get(from).map(|_| from)
    }
}

/// What the page is laid out against: where its node was laid out, and
/// which way the text runs.
///
/// Apart from [`Paged`] because the layout is what this decides and the
/// pages are what it produces - a system that lays them out again cannot
/// hold both.
#[derive(bevy_ecs::system::SystemParam)]
pub struct Dividing<'w, 's> {
    flow: Res<'w, Flow>,
    slots: Query<'w, 's, (&'static Slot, Ref<'static, UiArea>)>,
}

impl Dividing<'_, '_> {
    /// Whether either moved this frame.
    pub fn is_changed(&self) -> bool {
        self.flow.is_changed() || self.page_area().is_some_and(|area| area.is_changed())
    }

    /// Which way the text runs.
    pub fn orientation(&self) -> Orientation {
        self.flow.orientation()
    }

    /// Where the page is drawn, which the layout is measured against and
    /// which anchors anything the page has to place on the screen.
    pub fn page(&self) -> Rect {
        self.page_area().map_or(Rect::ZERO, |area| fixed(*area))
    }

    fn page_area(&self) -> Option<Ref<'_, UiArea>> {
        placement(&self.slots, Slot::Page)
    }
}

/// The pages as they are laid out, which one is on screen, which way the
/// text runs, and how big the screen it is drawn on is.
#[derive(bevy_ecs::system::SystemParam)]
pub struct Paged<'w, 's> {
    pub pages: Res<'w, Pages>,
    pub view: Res<'w, View>,
    screen: Dividing<'w, 's>,
}

impl Paged<'_, '_> {
    /// Whether any of them moved this frame.
    pub fn is_changed(&self) -> bool {
        self.pages.is_changed() || self.view.is_changed() || self.screen.is_changed()
    }

    /// The page on screen.
    pub fn page(&self) -> Option<&Page> {
        self.pages.get(self.view.index())
    }

    /// Which way the text runs.
    pub fn orientation(&self) -> Orientation {
        self.screen.orientation()
    }

    /// The cells of the page the glyph at `byte` is drawn across, counted
    /// from the page's own origin: the content space a popover anchored to
    /// the page names its cell in, which plurimus maps onto the screen.
    ///
    /// The glyph rather than the unit it belongs to: punctuation binds to
    /// the word beside it, so a unit may begin a bracket or two before the
    /// word a popup is about. A character's pinyin is drawn for the same
    /// byte, so its reading counts as part of it and a card never covers
    /// the reading of the word it explains.
    pub fn glyph_of(&self, text: &str, byte: usize) -> Option<Rect> {
        let page = self.page()?;
        glyphs(text, page, self.orientation())
            .into_iter()
            .filter(|glyph| glyph.byte == Some(byte))
            .map(|glyph| glyph.cells())
            .reduce(Rect::union)
    }

    /// Where the page is drawn on the screen.
    pub fn drawn_at(&self) -> Rect {
        self.screen.page()
    }

    /// The word drawn in `cell` of the screen, and where in the text the
    /// glyph there starts: a glyph is hit across every cell it takes, and
    /// punctuation is the word it binds to.
    pub fn word_drawn_at(&self, reading: &Reading, cell: Position) -> Option<(usize, usize)> {
        let page = self.page()?;
        let area = self.screen.page();
        let glyph = glyphs(reading.document().text(), page, self.orientation())
            .into_iter()
            .find(|glyph| {
                let cells = glyph.cells();
                Rect::new(area.x + cells.x, area.y + cells.y, cells.width, 1).contains(cell)
            })?;
        let byte = glyph.byte?;
        Some((word_starting_in(reading, page.unit_at(byte)?)?, byte))
    }
}

/// Swaps between reading in lines and reading in columns.
pub fn toggle_orientation(_: In<Args>, mut flow: ResMut<Flow>) -> Outcome {
    flow.0 = flow.0.toggled();
    Outcome::Done
}

/// Lays the text out again whenever what it is laid out against changes.
pub fn repaginate(
    reading: Res<Reading>,
    (sizes, shape): (Res<PictureSizes>, Res<CellShape>),
    screen: Dividing,
    preferences: Res<Preferences>,
    mut pages: ResMut<Pages>,
) {
    let (area, orientation) = (screen.page(), screen.orientation());
    let is_annotated = preferences.settings().pinyin && orientation == Orientation::Horizontal;
    let (last_area, last_orientation, was_annotated) = pages.laid_for;
    let is_regrouped = reading.is_changed()
        || sizes.is_changed()
        || shape.is_changed()
        || (last_orientation, was_annotated) != (orientation, is_annotated);
    if !is_regrouped && last_area == area {
        return;
    }
    let pages = &mut *pages;
    let text = reading.document().text();
    if is_regrouped {
        let laid = Laid {
            syllables: is_annotated.then(|| reading.syllables()),
            ..reading.laid()
        };
        pages.grouped = Grouped::new(text, laid, orientation, &|href| sizes.cells(href, *shape));
    }
    pages.laid_for = (area, orientation, is_annotated);
    pages.laid = pages.grouped.paginate(text, area);
}

/// Keeps the page on screen one that exists, which a resize or a new text
/// can otherwise leave behind.
pub fn clamp_page(pages: Res<Pages>, mut view: ResMut<View>) {
    if !pages.is_changed() {
        return;
    }
    let last = pages.count().saturating_sub(1);
    if view.index > last {
        view.index = last;
    }
}

#[cfg(test)]
mod tests {
    use crate::reader::{Block, BlockKind, Book, Chapter, PageDirection};
    use bevy_input::keyboard::Key;

    use super::Flow;
    use crate::ui::reading::layout::Orientation;
    use crate::ui::reading::state::Reading;
    use crate::ui::test_harness::{
        headless_app, headless_book_app, page_index, page_rows, read_text, settle, styled_page_rows,
    };
    use plurimus::testing::{character, composed_frame, press_key};

    /// A right-to-left spine is a vertically set book, and opening it in
    /// horizontal lines would be reading it the wrong way round.
    #[test]
    fn a_rightward_book_opens_in_columns() {
        assert_eq!(
            Flow::along(PageDirection::RightToLeft).orientation(),
            Orientation::Vertical
        );
        assert_eq!(
            Flow::along(PageDirection::LeftToRight).orientation(),
            Orientation::Horizontal
        );
    }

    /// The one mark the text carries rather than the reading, and it is
    /// laid first so the focus and the voice read correctly over it.
    #[test]
    fn a_heading_is_drawn_apart_from_the_text_under_it() {
        let mut chapter = Chapter::from_text("第一章\n今天天氣很好。".to_owned());
        chapter.blocks[0].kind = BlockKind::Heading(1);
        let mut app = headless_book_app(Some(Book {
            chapters: vec![chapter],
            ..Book::default()
        }));
        settle(&mut app);

        let rows = page_rows(&app);
        let styled = styled_page_rows(&app);
        let heading = rows
            .iter()
            .position(|row| row.contains('第'))
            .expect("the heading is drawn");
        let text = rows
            .iter()
            .position(|row| row.contains('氣'))
            .expect("the text is drawn");

        assert!(text > heading + 1, "no line of air between them: {rows:?}");
        assert_ne!(styled[heading].chars().next(), Some('.'), "{styled:?}");
    }

    /// A scene break and a picture carry no text, so they would vanish off
    /// the page unless something stands for them.
    #[test]
    fn a_block_that_carries_no_text_is_drawn_as_a_mark() {
        let mut chapter = Chapter::from_text("今天天氣很好。".to_owned());
        chapter.blocks.push(Block {
            kind: BlockKind::Rule,
            span: 21..21,
        });
        chapter
            .blocks
            .push(Block::image(21..21, "cover.jpg", "封面"));
        let mut app = headless_book_app(Some(Book {
            chapters: vec![chapter],
            ..Book::default()
        }));
        settle(&mut app);

        let frame = composed_frame(&app);
        assert!(frame.contains('＊'), "{frame}");
        assert!(frame.contains("〔圖〕封面"), "{frame}");
    }

    #[test]
    fn an_imported_text_is_drawn_in_lines() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");

        assert!(composed_frame(&app).contains("今天天氣很好。"));
    }

    /// What a text is grouped into is kept for the next size of the page,
    /// and must not outlive the text, even where nothing but it changes, as
    /// when it is read again by another dictionary.
    #[test]
    fn a_text_read_again_is_laid_out_by_its_new_words() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");

        let mut reading = app.world_mut().resource_mut::<Reading>();
        reading.open("你好世界。".to_owned());
        settle(&mut app);

        let rows = page_rows(&app);
        assert_eq!(rows[0].trim_end(), "你好世界。", "{rows:?}");
    }

    #[test]
    fn v_turns_the_page_on_its_side() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        let horizontal = composed_frame(&app);
        press_key(&mut app, character('v'));
        let vertical = composed_frame(&app);

        assert!(horizontal.contains("今天天氣"));
        assert!(!vertical.contains("今天天氣"));
        let rows = page_rows(&app);
        assert!(rows[0].trim_end().ends_with('今'));
        assert!(rows[1].trim_end().ends_with('天'));
    }

    #[test]
    fn page_down_turns_the_page_and_page_up_comes_back() {
        let mut app = headless_app();
        read_text(&mut app, &"今天天氣很好。".repeat(120));

        press_key(&mut app, Key::PageDown);
        assert_eq!(page_index(&app), 1);
        settle(&mut app);
        assert_eq!(page_index(&app), 1, "the page turn was undone");
        assert!(composed_frame(&app).contains("2/"));
        press_key(&mut app, Key::PageUp);
        assert_eq!(page_index(&app), 0);
    }

    #[test]
    fn the_focused_word_is_picked_out_and_the_rest_is_not() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        let styled = styled_page_rows(&app);

        // The focus starts on 今天, whose two glyphs and the cells they
        // trail into are styled apart from what follows.
        let first = styled.first().expect("a first row").to_owned();
        let focused: Vec<char> = first.chars().take(4).collect();
        assert_eq!(focused, [focused[0]; 4], "focus not picked out: {first}");
        assert_ne!(
            first.chars().nth(4),
            Some(focused[0]),
            "focus spilled past the word: {first}"
        );
    }

    #[test]
    fn the_page_follows_the_focus() {
        let mut app = headless_app();
        read_text(&mut app, &"今天天氣很好。".repeat(120));

        assert_eq!(page_index(&app), 0);
        for _ in 0..40 {
            press_key(&mut app, Key::ArrowDown);
        }
        assert_ne!(page_index(&app), 0, "the page did not follow the focus");
    }

    #[test]
    fn the_last_page_does_not_turn_past_itself() {
        let mut app = headless_app();
        read_text(&mut app, "你好");

        press_key(&mut app, Key::PageDown);
        assert_eq!(page_index(&app), 0);
        assert!(composed_frame(&app).contains("1/1"));
    }
}
