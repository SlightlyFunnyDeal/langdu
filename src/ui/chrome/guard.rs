//! The notice that stands in for the frame below the size it is laid out
//! for.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Added, Commands, Component, Entity, Query, Res, With};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::text::{Line, Text};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::terminal::TerminalSize;
use plurimus::ui::stack::GlobalZIndex;
use plurimus::widget::{Hidden, Propagate, TerminalWidget, UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::chrome::overlay::blank;

/// The smallest terminal the frame is laid out in.
pub const MIN_SIZE: TerminalSize = TerminalSize::new(80, 24);

/// Above every overlay, since it stands for the whole screen.
pub const NOTICE_Z: GlobalZIndex = GlobalZIndex(i32::MAX);

/// The notice itself.
#[derive(Component, Debug)]
pub struct Notice;

/// Spawns the notice, hidden until the terminal is too small.
pub fn spawn_notice(commands: &mut Commands) {
    commands.spawn((
        Notice,
        UiWidget::default(),
        UiArea::Fill,
        NOTICE_Z,
        Propagate(Hidden),
    ));
}

const fn fits(size: TerminalSize) -> bool {
    size.cols >= MIN_SIZE.cols && size.rows >= MIN_SIZE.rows
}

/// Shows the notice below [`MIN_SIZE`], saying how big the terminal is,
/// and hides it at or above.
pub fn guard_size(
    size: Res<TerminalSize>,
    spawned: Query<(), Added<Notice>>,
    mut notices: Query<(Entity, &mut UiWidget), With<Notice>>,
    mut commands: Commands,
) {
    if !size.is_changed() && spawned.is_empty() {
        return;
    }
    for (notice, mut widget) in &mut notices {
        if fits(*size) {
            commands.entity(notice).insert(Propagate(Hidden));
            continue;
        }
        *widget = UiWidget::new(TooSmall(*size));
        commands.entity(notice).remove::<Propagate<Hidden>>();
    }
}

/// The notice as it is drawn: the screen blanked, and two lines centred
/// in it.
#[derive(Debug)]
struct TooSmall(TerminalSize);

impl TerminalWidget for TooSmall {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        blank(area, buffer);
        let needed = t!(
            "guard.needed",
            cols = MIN_SIZE.cols,
            rows = MIN_SIZE.rows,
            width = self.0.cols,
            height = self.0.rows
        );
        let said = Text::from(vec![
            Line::raw(t!("guard.title")).centered(),
            Line::raw(needed).centered(),
        ]);
        let top = area.height.saturating_sub(said.height() as u16) / 2;
        let rows = Rect::new(area.x, area.y + top, area.width, area.height - top);
        Widget::render(said, rows, buffer);
    }
}

#[cfg(test)]
mod tests {
    use plurimus::terminal::TerminalSize;

    use crate::ui::test_harness::{headless_app, settle};
    use plurimus::testing::composed_frame;

    fn at(size: TerminalSize) -> String {
        let mut app = headless_app();
        app.insert_resource(size);
        settle(&mut app);
        composed_frame(&app)
    }

    #[test]
    fn below_the_minimum_the_notice_says_how_big_the_terminal_is() {
        for (cols, rows) in [(79, 24), (80, 23), (64, 20)] {
            let frame = at(TerminalSize::new(cols, rows));

            assert!(frame.contains("視 窗 太 小"), "{frame}");
            assert!(frame.contains(&format!("{cols}×{rows}")), "{frame}");
            assert!(
                !frame.contains("朗 讀"),
                "the frame showed through: {frame}"
            );
        }
    }

    #[test]
    fn at_the_minimum_the_frame_is_drawn_and_no_notice() {
        let frame = at(super::MIN_SIZE);

        assert!(!frame.contains("視 窗 太 小"), "{frame}");
        assert!(frame.starts_with('╭') && frame.contains("朗 讀"), "{frame}");
    }
}
