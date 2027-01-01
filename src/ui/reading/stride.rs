//! The arrows held under Alt and under Ctrl: a longer step the same way.
//!
//! Each turns where its arrow points into a line the reader already has,
//! so what a sentence, a page or a chapter step does is written once.

use crate::common::command::{Args, Outcome, reading};
use bevy_ecs::prelude::{Commands, Res};
use bevy_ecs::system::In;

use crate::ui::chrome::command::registry::Registry;
use crate::ui::reading::navigate::{Step, direction_in, step};
use crate::ui::reading::page::Paged;

/// The line `line_for` gives the step `args` points to under `context`.
fn pointed_line(
    args: &Args,
    context: &Paged,
    line_for: fn(Step) -> &'static str,
) -> Result<&'static str, Outcome> {
    let direction = direction_in(args)?;
    Ok(line_for(step(direction, context.orientation())))
}

/// Runs the line `args` points to, or says why there is none.
fn run_pointed(
    args: &Args,
    context: &Paged,
    (registry, commands): (&Registry, &mut Commands),
    line_for: fn(Step) -> &'static str,
) -> Outcome {
    match pointed_line(args, context, line_for) {
        Ok(line) => {
            registry.run_line(commands, line);
            Outcome::Done
        }
        Err(refused) => refused,
    }
}

/// A sentence along the line, a page across the lines.
const fn stride_line(step: Step) -> &'static str {
    match step {
        Step::Advance => reading::SENTENCE_NEXT.name,
        Step::Retreat => reading::SENTENCE_PREVIOUS.name,
        Step::CrossOn => reading::PAGE_NEXT.name,
        Step::CrossBack => reading::PAGE_PREVIOUS.name,
    }
}

/// A page either way: on where the text goes on, back where it came from.
pub(crate) const fn page_line(step: Step) -> &'static str {
    if step.is_onward() {
        reading::PAGE_NEXT.name
    } else {
        reading::PAGE_PREVIOUS.name
    }
}

/// A chapter either way: on where the text goes on, back where it came from.
const fn chapter_line(step: Step) -> &'static str {
    if step.is_onward() {
        reading::CHAPTER_NEXT.name
    } else {
        reading::CHAPTER_PREVIOUS.name
    }
}

/// Moves a sentence along the line or a page across the lines, the way it
/// is pointed.
pub fn stride_focus(
    In(args): In<Args>,
    context: Paged,
    registry: Res<Registry>,
    mut commands: Commands,
) -> Outcome {
    run_pointed(&args, &context, (&registry, &mut commands), stride_line)
}

/// Turns to the chapter the way it is pointed leads to.
pub fn move_chapter(
    In(args): In<Args>,
    context: Paged,
    registry: Res<Registry>,
    mut commands: Commands,
) -> Outcome {
    run_pointed(&args, &context, (&registry, &mut commands), chapter_line)
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use bevy_input::keyboard::Key;

    use crate::ui::test_harness::{
        answer_speech, chapter, fixture_book, focused, headless_app, headless_book_app, hold_under,
        page_index, read_text, voiced,
    };
    use crate::ui::voice::transport::Transport;
    use plurimus::input::KeyModifiers;
    use plurimus::testing::press_key_with;
    use plurimus::testing::{character, press_key};

    const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

    /// Enough of one sentence over and over to fill several pages.
    fn pages_of_text() -> App {
        let mut app = headless_app();
        read_text(&mut app, &"今天天氣很好。".repeat(400));
        app
    }

    fn three_chapters() -> App {
        headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。", "再見。"])))
    }

    fn turned(mut app: App) -> App {
        press_key(&mut app, character('v'));
        app
    }

    /// Along the line, Alt steps a sentence: right and left across a
    /// line, down and up once the text runs in columns.
    #[test]
    fn alt_along_the_line_steps_a_sentence() {
        for (app, on, back) in [
            (headless_app(), Key::ArrowRight, Key::ArrowLeft),
            (turned(headless_app()), Key::ArrowDown, Key::ArrowUp),
        ] {
            let mut app = app;
            read_text(&mut app, TWO_SENTENCES);

            press_key_with(&mut app, on.clone(), KeyModifiers::none().with_alt(true));
            assert_eq!(focused(&app), Some("你好"), "{on:?}");
            press_key_with(&mut app, back.clone(), KeyModifiers::none().with_alt(true));
            assert_eq!(focused(&app), Some("今天"), "{back:?}");
        }
    }

    /// A sentence holding no word - a closing quote alone on its line - is
    /// stepped over either way rather than stopped at.
    #[test]
    fn a_sentence_with_no_word_is_stepped_over() {
        let mut app = headless_app();
        read_text(&mut app, "日本人來了！\n」\n孩子不哭了。");

        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!(focused(&app), Some("孩"));
        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!(focused(&app), Some("日"));
    }

    /// Off a chapter's last sentence, Alt steps into the next at its top;
    /// off its first, into the one before at its last sentence's start,
    /// where a sentence step back arrives, rather than at its last word.
    #[test]
    fn alt_off_a_chapters_edge_steps_into_the_one_beside() {
        let mut app = headless_book_app(Some(fixture_book(&[TWO_SENTENCES, "再見。"])));
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!(focused(&app), Some("你好"));

        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), focused(&app)), (1, Some("再")));

        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), focused(&app)), (0, Some("你好")));
    }

    /// While the voice reads, Alt off a chapter's edge reads on into the
    /// one beside: its first sentence going on, its last going back.
    #[test]
    fn alt_off_a_chapters_edge_reads_on_into_the_one_beside() {
        let book = fixture_book(&[TWO_SENTENCES, "再見。"]);
        let mut app = voiced(headless_book_app(Some(book)));
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        press_key(&mut app, character(' '));
        answer_speech(&mut app);

        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), reading_from(&app)), (1, Some(0)));

        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), reading_from(&app)), (0, Some(1)));
    }

    fn reading_from(app: &App) -> Option<usize> {
        app.world().resource::<Transport>().sounding_from()
    }

    /// The book's own ends stop it, as they stop the bare arrows.
    #[test]
    fn alt_off_the_books_ends_stays() {
        let mut app = headless_book_app(Some(fixture_book(&[TWO_SENTENCES, "再見。"])));
        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), focused(&app)), (0, Some("今天")));

        press_key(&mut app, character(']'));
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        assert_eq!((chapter(&app), focused(&app)), (1, Some("再")));
    }

    /// Across the lines, Alt turns a page: down and up across lines, left
    /// and right across columns, which run right to left.
    #[test]
    fn alt_across_the_lines_turns_a_page() {
        for (mut app, on, back) in [
            (pages_of_text(), Key::ArrowDown, Key::ArrowUp),
            (turned(pages_of_text()), Key::ArrowLeft, Key::ArrowRight),
        ] {
            press_key_with(&mut app, on.clone(), KeyModifiers::none().with_alt(true));
            assert_eq!(page_index(&app), 1, "{on:?}");
            press_key_with(&mut app, back.clone(), KeyModifiers::none().with_alt(true));
            assert_eq!(page_index(&app), 0, "{back:?}");
        }
    }

    /// Ctrl turns a chapter whichever arrow: on the way the text goes on,
    /// back the way it came, in lines and in columns.
    #[test]
    fn ctrl_turns_a_chapter_either_way() {
        for (mut app, pairs) in [
            (
                three_chapters(),
                [
                    (Key::ArrowRight, Key::ArrowLeft),
                    (Key::ArrowDown, Key::ArrowUp),
                ],
            ),
            (
                turned(three_chapters()),
                [
                    (Key::ArrowDown, Key::ArrowUp),
                    (Key::ArrowLeft, Key::ArrowRight),
                ],
            ),
        ] {
            for (on, back) in pairs {
                press_key_with(&mut app, on.clone(), KeyModifiers::none().with_ctrl(true));
                assert_eq!(chapter(&app), 1, "{on:?}");
                press_key_with(&mut app, back.clone(), KeyModifiers::none().with_ctrl(true));
                assert_eq!(chapter(&app), 0, "{back:?}");
            }
        }
    }

    /// Held, Alt keeps striding; Ctrl turns one chapter however long it is
    /// held, each one being a load.
    #[test]
    fn a_held_stride_repeats_and_a_held_chapter_does_not() {
        let mut app = pages_of_text();
        hold_under(&mut app, Key::Alt, Key::ArrowDown, 2);
        assert_eq!(page_index(&app), 3);

        let mut app = three_chapters();
        hold_under(&mut app, Key::Control, Key::ArrowRight, 2);
        assert_eq!(chapter(&app), 1);
    }
}
