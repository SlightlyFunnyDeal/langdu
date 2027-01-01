//! The drills a learner reads aloud with: one sentence over and over, and
//! a silence after each to say it back in.
//!
//! Both are the session's, as a queue that follows the reading is, and
//! either is on without the other. What each does is done as a sentence
//! ends and as one starts, so neither changes the sentence sounding.

use bevy_ecs::prelude::{ResMut, Resource};
use bevy_ecs::system::In;
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::toast::Toasts;

/// Which drills are on.
#[derive(Debug, Default, Resource)]
pub struct Drills {
    is_looping: bool,
    is_shadowing: bool,
}

impl Drills {
    /// Whether a finished sentence is read again rather than the next.
    pub const fn is_looping(&self) -> bool {
        self.is_looping
    }

    /// Whether a sentence is followed by a silence as long as it sounded.
    pub const fn is_shadowing(&self) -> bool {
        self.is_shadowing
    }
}

/// Turns reading one sentence over and over on or off.
pub fn toggle_loop(_: In<Args>, mut drills: ResMut<Drills>, mut toasts: ResMut<Toasts>) -> Outcome {
    drills.is_looping = !drills.is_looping;
    toasts.say(if drills.is_looping {
        t!("drills.loop.on")
    } else {
        t!("drills.loop.off")
    });
    Outcome::Done
}

/// Turns the silence to say each sentence back in on or off.
pub fn toggle_shadow(
    _: In<Args>,
    mut drills: ResMut<Drills>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    drills.is_shadowing = !drills.is_shadowing;
    toasts.say(if drills.is_shadowing {
        t!("drills.shadow.on")
    } else {
        t!("drills.shadow.off")
    });
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy_app::App;
    use bevy_input::keyboard::Key;

    use crate::client::settings::{Setting, Speed};
    use crate::ui::test_harness::{
        answer_speech, change_setting, headless_app, read_text, said, settle, voiced,
    };
    use crate::ui::voice::playback::Player;
    use crate::ui::voice::transport::Transport;
    use plurimus::input::KeyModifiers;
    use plurimus::testing::press_key_with;
    use plurimus::testing::{character, press_key};

    const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

    /// Two sentences being read aloud from the first, `keys` pressed before.
    fn reading_with(keys: &[char]) -> App {
        let mut app = voiced(headless_app());
        read_text(&mut app, TWO_SENTENCES);
        for key in keys {
            press_key(&mut app, character(*key));
        }
        press_key(&mut app, character(' '));
        answer_speech(&mut app);
        app
    }

    fn finish(app: &mut App) {
        app.world().resource::<Player>().pretend_finished();
        settle(app);
    }

    fn sentence(app: &App) -> Option<usize> {
        app.world().resource::<Transport>().reading_from()
    }

    fn player(app: &App) -> &Player {
        app.world().resource::<Player>()
    }

    /// The loop follows the voice to another sentence, and lets go when it
    /// is turned off.
    #[test]
    fn a_loop_reads_the_sentence_again_until_it_is_turned_off() {
        let mut app = reading_with(&['A']);
        let plays = player(&app).plays();
        finish(&mut app);
        assert_eq!(sentence(&app), Some(0));
        assert_eq!(player(&app).plays(), plays + 1, "it was not played again");

        press_key(&mut app, character('A'));
        finish(&mut app);
        assert_eq!(sentence(&app), Some(1));
    }

    #[test]
    fn each_drill_says_what_it_was_turned_to() {
        let mut app = headless_app();
        read_text(&mut app, TWO_SENTENCES);
        for (key, told) in [
            ('A', "單句循環：開"),
            ('A', "單句循環：關"),
            ('S', "跟讀：開"),
            ('S', "跟讀：關"),
        ] {
            press_key(&mut app, character(key));
            assert_eq!(said(&app), Some(told));
        }
    }

    #[test]
    fn a_loop_moves_with_the_sentence_keys() {
        let mut app = reading_with(&['A']);
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
        answer_speech(&mut app);
        finish(&mut app);

        assert_eq!(sentence(&app), Some(1));
    }

    /// The silence is as long as the sentence sounds, at the speed it is
    /// played at: the double's sentence lasts a second.
    #[test]
    fn a_shadowed_sentence_is_followed_by_a_silence_as_long() {
        let app = reading_with(&[]);
        assert_eq!(player(&app).silence().after, Duration::ZERO);

        let mut app = voiced(headless_app());
        let speed = Speed::of(0.5).expect("a step");
        change_setting(&mut app, &Setting::Speed(speed));
        read_text(&mut app, TWO_SENTENCES);
        press_key(&mut app, character('S'));
        press_key(&mut app, character(' '));
        answer_speech(&mut app);

        assert_eq!(player(&app).silence().after, Duration::from_secs(2));
        finish(&mut app);
        assert_eq!(sentence(&app), Some(1), "it did not read on after it");
    }

    #[test]
    fn both_drills_repeat_one_sentence_with_a_silence_after_each() {
        let mut app = reading_with(&['A', 'S']);
        finish(&mut app);

        assert_eq!(sentence(&app), Some(0));
        assert!(player(&app).silence().after > Duration::ZERO);
    }
}
