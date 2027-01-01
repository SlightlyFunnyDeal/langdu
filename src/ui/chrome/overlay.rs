//! What stands over the page: who holds the keyboard while it does,
//! the height it is stacked at, the box it is laid out in, and nothing of
//! the screen beneath showing through it.
//!
//! A widget writes only the cells it has something to put in, so a bordered
//! box drawn over the page leaves the page in every cell its own content
//! does not reach.

mod focus;
mod list;
mod place;
mod standing;

use crate::common::command::{Args, Outcome};
use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::{Commands, Component, Entity, IntoScheduleConfigs, Query, With};
use bevy_ecs::system::In;
use bevy_ui::UiSystems;
use plurimus::ratatui_core::buffer::{Buffer, CellWidth};
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_widgets::clear::Clear;
use plurimus::ui::modal::ModalOpen;
use plurimus::ui::stack::GlobalZIndex;
use plurimus::widget::{TerminalWidget, UiWidget};

pub use focus::OverlayFocus;
pub use list::{
    GAP, ListRows, ListTop, Pick, Skipped, columns, first_in_list, last_in_list, next_in_list,
    page_down_in_list, page_up_in_list, previous_in_list, rows_in_view, spawn_input_list,
    spawn_pick_list,
};
pub use place::{centred, footed, shared};
pub(crate) use standing::boxed;
pub use standing::{CloseOverlay, Standing, Stays};

/// The border an overlay draws in, which its content sits inside.
pub const BORDER: u16 = 1;

/// The cell an overlay keeps clear inside its border, either side.
pub const PADDING: u16 = 1;

/// The stack the overlays keep, and the boxes they are laid out in.
pub fn add_overlays(app: &mut App) {
    app.init_resource::<OverlayFocus>();
    app.add_systems(PostUpdate, place::centre_boxes.before(UiSystems::Layout));
}

/// The open overlays' roots, and the height each is stacked at.
type Roots<'w, 's> = Query<'w, 's, (Entity, &'static GlobalZIndex), With<ModalOpen>>;

/// The overlay standing over every other.
fn topmost(roots: &Roots) -> Option<Entity> {
    let (root, _) = roots.iter().max_by_key(|(_, height)| height.0)?;
    Some(root)
}

/// Closes the topmost overlay.
pub fn close_overlay(_: In<Args>, roots: Roots, mut commands: Commands) -> Outcome {
    if let Some(root) = topmost(&roots) {
        commands.trigger(CloseOverlay { entity: root });
    }
    Outcome::Done
}

/// Paints `area` over, leaving nothing of what was beneath it, and mends
/// the wide glyphs it cut in half along the way.
///
/// A wide glyph owns the cell after it, and the presenter only writes what
/// changed: a cell it owns is skipped, so anything drawn there never reaches
/// the terminal and the glyph is left covering it. An overlay landing
/// mid-glyph therefore has to blank the whole of that glyph, not only the
/// half inside its own area, or the terminal keeps drawing it over the
/// overlay's own border.
pub fn blank(area: Rect, buffer: &mut Buffer) {
    Widget::render(Clear, area, buffer);
    for y in area.top()..area.bottom() {
        blank_wide_glyph_before(area.left(), y, buffer);
        blank_orphaned_half(area.right(), y, buffer);
    }
}

/// Blanks the glyph ending inside `x`, which the overlay has cut in half.
fn blank_wide_glyph_before(x: u16, y: u16, buffer: &mut Buffer) {
    let Some(before) = x.checked_sub(1) else {
        return;
    };
    if let Some(cell) = buffer.cell_mut(Position::new(before, y))
        && cell.cell_width() > 1
    {
        cell.reset();
    }
}

/// Blanks the half a glyph left behind, whose own cell the overlay took.
fn blank_orphaned_half(x: u16, y: u16, buffer: &mut Buffer) {
    if let Some(cell) = buffer.cell_mut(Position::new(x, y))
        && cell.symbol().is_empty()
    {
        cell.reset();
    }
}

/// An overlay's own blank area, for one whose face is drawn by something
/// else - a framework-styled pane, or a widget of its own that does not
/// cover the whole of it.
#[derive(Component, Debug)]
pub struct Backdrop;

impl TerminalWidget for Backdrop {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        blank(area, buffer);
    }
}

impl Backdrop {
    /// The widget that draws it.
    pub fn widget() -> UiWidget {
        UiWidget::new(Self)
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use bevy_ecs::prelude::{Component, Entity, With};
    use bevy_input::keyboard::Key;
    use plurimus::ratatui_core::buffer::CellWidth;
    use plurimus::ratatui_core::layout::Rect;
    use plurimus::render::{FrameBuffer, TerminalRenderApp};
    use plurimus::terminal::TerminalSize;
    use plurimus::ui::modal::{DismissCause, ModalDismiss};
    use plurimus::ui::stack::GlobalZIndex;

    use crate::ui::chrome::confirm::ConfirmRoot;
    use crate::ui::chrome::help::{Help, HelpRoot, HelpRow};
    use crate::ui::chrome::palette::view::PaletteRoot;
    use crate::ui::chrome::settings::SettingsRoot;
    use crate::ui::chrome::toast::Toasts;
    use crate::ui::reading::toc::ContentsBox;
    use crate::ui::test_harness::{
        fetching, fixture_book, headless_app, headless_book_app, is_open, jobs_screen, marked,
        read_text, run_command, settle, symbol_at,
    };
    use plurimus::input::KeyModifiers;
    use plurimus::testing::press_key_with;
    use plurimus::testing::{character, composed_frame, press_key};

    /// A help row the box holds at 120 by 40 but not at 80 by 24.
    const LONG_ONLY_ROW: usize = 18;

    /// How a help row is drawn: its doc, or its area's name, a cell a
    /// glyph.
    fn drawn(row: &HelpRow) -> String {
        let said = match row {
            HelpRow::Area(name) => name,
            HelpRow::Key { doc, .. } => doc,
        };
        let glyphs: Vec<String> = said.chars().map(String::from).collect();
        glyphs.join(" ")
    }

    /// An overlay open across a resize is laid out again in the body it
    /// now has: centred, its share of it, its frame drawn there and its
    /// list as long as the new box holds.
    #[test]
    fn an_open_overlay_follows_a_resize() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        press_key(&mut app, character('?'));
        settle(&mut app);
        let row = drawn(&app.world().resource::<Help>().rows()[LONG_ONLY_ROW]);
        assert_eq!(marked::<HelpRoot>(&app), Rect::new(11, 4, 58, 15));
        assert!(
            !composed_frame(&app).contains(&row),
            "the box held it already"
        );

        app.insert_resource(TerminalSize::new(120, 40));
        settle(&mut app);
        settle(&mut app);

        let after = marked::<HelpRoot>(&app);
        assert_eq!(after, Rect::new(16, 6, 88, 27));
        assert_eq!(symbol_at(&app, after.x, after.y), "╭");
        let frame = composed_frame(&app);
        assert!(
            frame.contains(&row),
            "the list kept its old length: {frame}"
        );
    }

    /// A toast is news about whatever stands, so it is drawn over an
    /// overlay where the two meet rather than hidden under it.
    #[test]
    fn a_toast_stands_over_an_open_overlay() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        press_key(&mut app, character('?'));
        app.world_mut()
            .resource_mut::<Toasts>()
            .say("字典已經更新了");
        app.world_mut().resource_mut::<Toasts>().say("好");
        settle(&mut app);
        settle(&mut app);

        let help = marked::<HelpRoot>(&app);
        let frame = composed_frame(&app);
        let row = frame
            .lines()
            .position(|row| row.contains("字 典 已 經 更 新 了"))
            .unwrap_or_else(|| panic!("the toast is hidden: {frame}"));
        assert!(
            (help.top()..help.bottom()).contains(&u16::try_from(row).unwrap_or(u16::MAX)),
            "the toast is not over the box: {frame}"
        );
    }

    /// Cells whose glyph the presenter will never write, because the wide
    /// glyph before them owns their column and is drawn over it.
    fn covered_borders(app: &bevy_app::App) -> usize {
        let buffer = &app
            .sub_app(TerminalRenderApp)
            .world()
            .resource::<FrameBuffer>()
            .0;
        let mut covered = 0;
        for y in buffer.area.top()..buffer.area.bottom() {
            for x in buffer.area.left()..buffer.area.right().saturating_sub(1) {
                let wide = buffer
                    .cell((x, y))
                    .is_some_and(|cell| cell.cell_width() > 1);
                let next = buffer
                    .cell((x + 1, y))
                    .map(|cell| cell.symbol().to_owned())
                    .unwrap_or_default();
                if wide && !next.is_empty() && "│┌└┐┘─".contains(next.as_str()) {
                    covered += 1;
                }
            }
        }
        covered
    }

    /// The contents beside the page is part of the page as far as an
    /// overlay is concerned: one opened over it covers its border too.
    #[test]
    fn an_overlay_covers_the_contents_beside_the_page() {
        let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好世界。"])));
        press_key(&mut app, character('t'));
        press_key(&mut app, character('?'));
        settle(&mut app);
        let (contents, help) = (marked::<ContentsBox>(&app), marked::<HelpRoot>(&app));
        assert!(contents.x < help.right(), "the two do not overlap");

        let frame = composed_frame(&app);
        for y in help.y + 1..help.bottom() - 1 {
            assert_ne!(symbol_at(&app, contents.x, y), "│", "row {y}: {frame}");
        }
    }

    /// The popup opens wherever the word is, so its border lands on a
    /// column of the page's own choosing - including the second half of a
    /// wide glyph, which the terminal would otherwise draw straight over.
    #[test]
    fn no_border_is_left_under_a_wide_glyph() {
        let mut app = headless_app();
        read_text(&mut app, &"今天天氣很好。".repeat(12));
        press_key(&mut app, Key::Enter);
        settle(&mut app);

        for step in 0..14 {
            settle(&mut app);
            assert_eq!(covered_borders(&app), 0, "at word {step}");
            press_key(&mut app, Key::ArrowRight);
        }
    }

    /// A wheel tick outside an overlay is a reader scrolling, so the overlay
    /// stays; a press outside it, or the picker asking, closes it.
    #[test]
    fn an_overlay_stays_through_a_wheel_tick_and_closes_on_a_dismiss() {
        for (cause, is_closed) in [
            (DismissCause::Wheel, false),
            (DismissCause::Press, true),
            (DismissCause::Requested, true),
        ] {
            let mut app = headless_app();
            jobs_screen(&mut app);
            let world = app.world_mut();
            let root = (world
                .query_filtered::<Entity, With<SettingsRoot>>()
                .single(world))
            .expect("the overlay is open on the jobs");
            world.trigger(ModalDismiss::new(root, cause));
            settle(&mut app);

            assert_eq!(!is_open::<SettingsRoot>(&mut app), is_closed, "{cause:?}");
        }
    }
    /// A page that arrives closes the settings from under the palette, and
    /// a question asked then still stands over the palette, not level with it.
    #[test]
    fn what_opens_after_a_lower_overlay_closed_stands_on_top() {
        let mut app = headless_app();
        let _running = fetching(&mut app, "https://example.com/slow");
        let page = fetching(&mut app, "https://example.com/");
        run_command(&mut app, "settings-open");
        settle(&mut app);
        press_key(&mut app, Key::F1);
        settle(&mut app);
        assert!(is_open::<SettingsRoot>(&mut app) && is_open::<PaletteRoot>(&mut app));

        page.send(Ok(fixture_book(&["今天天氣很好。"])))
            .expect("heard");
        settle(&mut app);
        settle(&mut app);
        assert!(
            !is_open::<SettingsRoot>(&mut app),
            "the page did not close it"
        );
        assert!(is_open::<PaletteRoot>(&mut app));
        press_key_with(
            &mut app,
            character('c'),
            KeyModifiers::none().with_ctrl(true),
        );
        settle(&mut app);

        assert!(height::<ConfirmRoot>(&mut app) > height::<PaletteRoot>(&mut app));
    }

    /// The height the `Root` overlay is stacked at.
    fn height<Root: Component>(app: &mut App) -> i32 {
        let world = app.world_mut();
        let mut roots = world.query_filtered::<&GlobalZIndex, With<Root>>();
        roots.single(world).expect("the overlay is open").0
    }
}
