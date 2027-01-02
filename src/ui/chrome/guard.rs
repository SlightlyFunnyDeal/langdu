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
pub const MIN_SIZE: TerminalSize = TerminalSize::new(40, 12);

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

    use crate::client::settings::{Language, Setting};
    use crate::test_process::in_own_process;
    use crate::ui::chrome::hints::bar::TOUCH_ROWS;
    use crate::ui::test_harness::{
        change_setting, fixture_book, headless_app, headless_book_app, run_command, settle,
        touch_on, voiced,
    };
    use plurimus::testing::composed_frame;

    fn at(size: TerminalSize) -> String {
        let mut app = headless_app();
        app.insert_resource(size);
        settle(&mut app);
        composed_frame(&app)
    }

    #[test]
    fn below_the_minimum_the_notice_says_how_big_the_terminal_is() {
        for (cols, rows) in [(39, 12), (40, 11), (32, 10)] {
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

    /// The lines that bring up each screen over the page, run in turn.
    const SCREENS: [&[&str]; 28] = [
        &[],
        &["pinyin-toggle"],
        &["orientation-toggle"],
        &["translation-toggle"],
        &["contents-toggle"],
        &["contents-toggle", "translation-toggle"],
        &["dictionary-toggle"],
        &["find-open"],
        &["help-open"],
        &["palette-open"],
        &["sheet-open"],
        &["settings-open"],
        &["queue-chapter", "settings-open", "tab-go 2"],
        &["settings-open", "tab-go 3"],
        &["settings-open", "tab-go 4"],
        &["settings-open", "tab-go 5"],
        &[
            "settings-open",
            // Down to the voice's row, the eighth a terminal shows.
            "form-next",
            "form-next",
            "form-next",
            "form-next",
            "form-next",
            "form-next",
            "form-next",
            "form-toggle",
        ],
        &["dictionary-import"],
        &["news-open", "feed-add"],
        &["settings-open", "tab-go 4", "feed-remove"],
        &["messages-open"],
        &["paste-open"],
        &["page-open"],
        &["book-open"],
        &["recent-open"],
        &["news-open"],
        &["word-save", "words-open"],
        &["links-open"],
    ];

    /// Every screen is drawn, and none panics or covers a corner of the frame,
    /// in a terminal of `size` laid out for the keyboard and for a finger.
    fn every_screen_is_drawn(language: Language, size: TerminalSize) {
        let text = "今天天氣很好，我們一起去公園散步。".repeat(20);
        for is_touch in [false, true] {
            for lines in SCREENS {
                let book = fixture_book(&[text.as_str(), "你好。", "再見。"]);
                let mut app = voiced(headless_book_app(Some(book)));
                change_setting(&mut app, &Setting::Language(language));
                if is_touch {
                    touch_on(&mut app);
                }
                app.insert_resource(size);
                settle(&mut app);
                for line in lines {
                    run_command(&mut app, line);
                    settle(&mut app);
                }
                settle(&mut app);
                let frame = composed_frame(&app);
                let bar = if is_touch { TOUCH_ROWS } else { 1 };
                let foot = frame.lines().nth(usize::from(size.rows - bar - 1));
                let is_whole = |line: Option<&str>, [left, right]: [char; 2]| {
                    line.is_some_and(|line| line.starts_with(left) && line.ends_with(right))
                };
                assert!(
                    is_whole(frame.lines().next(), ['╭', '╮']) && is_whole(foot, ['╰', '╯']),
                    "{lines:?}, touch {is_touch}:\n{frame}"
                );
            }
        }
    }

    #[test]
    fn every_screen_is_drawn_in_a_small_terminal() {
        every_screen_is_drawn(Language::ZhHant, super::MIN_SIZE);
        every_screen_is_drawn(Language::ZhHant, TerminalSize::new(60, 20));
    }

    /// The words are longer in English, and the locale is the process's.
    #[test]
    fn every_screen_is_drawn_in_a_small_terminal_in_english() {
        in_own_process(
            "ui::chrome::guard::tests::every_screen_is_drawn_in_a_small_terminal_in_english",
            || {
                every_screen_is_drawn(Language::En, super::MIN_SIZE);
                every_screen_is_drawn(Language::En, TerminalSize::new(60, 20));
            },
        );
    }
}
