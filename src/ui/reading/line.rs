//! Home and End: the focus to either end of the line it is on.

use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::In;

use crate::ui::reading::navigate::Focus;
use crate::ui::reading::page::Paged;
use crate::ui::reading::state::Reading;

/// Puts the focus on the first word of its line, or with `IS_END` the
/// last; no page is turned, the line being on the one shown.
pub fn focus_line_edge<const IS_END: bool>(
    _: In<Args>,
    reading: Res<Reading>,
    context: Paged,
    mut focus: ResMut<Focus>,
) -> Outcome {
    let Some(index) = focus.index() else {
        return Outcome::Done;
    };
    if let Some(edge) = context.line_edge(&reading, index, IS_END)
        && edge != index
    {
        focus.move_to(edge);
    }
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use bevy_input::keyboard::Key;

    use crate::ui::test_harness::{focused, headless_app, page_index, read_text};
    use plurimus::testing::{character, press_key};

    /// Two lines, of four words and of two.
    const VERSE: &str = "今天天氣很好\n你好世界";

    /// End then Home cross the line the focus is on and no further, in
    /// lines and in columns alike.
    #[test]
    fn home_and_end_reach_either_end_of_the_line() {
        for is_turned in [false, true] {
            let mut app = headless_app();
            read_text(&mut app, VERSE);
            if is_turned {
                press_key(&mut app, character('v'));
            }

            press_key(&mut app, Key::End);
            assert_eq!(focused(&app), Some("好"), "turned: {is_turned}");
            press_key(&mut app, Key::Home);
            assert_eq!(focused(&app), Some("今天"), "turned: {is_turned}");
        }
    }

    /// On the second line they stay on the second line.
    #[test]
    fn home_and_end_keep_to_the_focused_line() {
        let mut app = headless_app();
        read_text(&mut app, VERSE);
        press_key(&mut app, Key::ArrowDown);

        press_key(&mut app, Key::End);
        assert_eq!(focused(&app), Some("世界"));
        press_key(&mut app, Key::Home);
        assert_eq!(focused(&app), Some("你好"));
    }

    /// The last line of a page is no reason to turn it.
    #[test]
    fn end_turns_no_page() {
        let mut app = headless_app();
        read_text(&mut app, &"今天天氣很好。".repeat(400));

        press_key(&mut app, Key::End);
        press_key(&mut app, Key::Home);

        assert_eq!(page_index(&app), 0);
    }
}
