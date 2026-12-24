//! What is left to read when the window never opens.

use bevy_app::App;
use bevy_window::Window;

use crate::client::log;
use crate::test_process::in_own_process;
use crate::ui::desktop::add_window;
use crate::ui::test_harness::temp_dir;

/// Off the main thread there is no event loop to be had, as where there is
/// no display.
#[test]
fn a_window_that_cannot_open_says_why_in_the_log() {
    in_own_process(
        "ui::desktop::tests::starting::a_window_that_cannot_open_says_why_in_the_log",
        || {
            let kept_in = temp_dir("starting");
            log::open(&kept_in).expect("the log opens");

            std::thread::spawn(|| add_window(&mut App::new(), Window::default()))
                .join()
                .expect_err("no window off the main thread");

            let said = std::fs::read_to_string(kept_in.join("langdu.log")).expect("the log");
            assert!(said.contains("the reader panicked"), "{said}");
            assert!(said.contains("main thread"), "{said}");
            let _ = std::fs::remove_dir_all(kept_in);
        },
    );
}
