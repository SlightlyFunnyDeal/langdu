//! The reading aids' commands: each changes its saved setting, as its
//! Settings row does.

use crate::client::settings::Setting;
use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::In;
use rust_i18n::t;

use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::layout::Orientation;
use crate::ui::reading::page::Flow;
use crate::ui::settings::Preferences;

/// Colours each character by its tone, or stops.
pub fn toggle_tones(
    _: In<Args>,
    mut preferences: ResMut<Preferences>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let tones = !preferences.settings().tones;
    if let Err(why) = preferences.change(&Setting::Tones(tones)) {
        toasts.warn(why);
    }
    Outcome::Done
}

/// Lays each horizontal line out with its pinyin under it, or without.
/// Turned on in vertical text, where it changes nothing, it says so.
pub fn toggle_pinyin(
    _: In<Args>,
    flow: Res<Flow>,
    mut preferences: ResMut<Preferences>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let pinyin = !preferences.settings().pinyin;
    if let Err(why) = preferences.change(&Setting::Pinyin(pinyin)) {
        toasts.warn(why);
        return Outcome::Done;
    }
    if pinyin && flow.orientation() == Orientation::Vertical {
        toasts.say(t!("pinyin.horizontal-only"));
    }
    Outcome::Done
}

/// Steps what the card shows of a reading to the next choice, and says which
/// it is now, since the card may be closed.
pub fn step_card_reading(
    _: In<Args>,
    mut preferences: ResMut<Preferences>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let reading = preferences.settings().card_reading.next();
    match preferences.change(&Setting::CardReading(reading)) {
        Ok(()) => toasts.say(t!("card.reading", reading = reading.label())),
        Err(why) => toasts.warn(why),
    }
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use bevy_app::App;

    use crate::client::settings::CardReading;
    use crate::ui::reading::layout::syllables_over;
    use crate::ui::reading::page::Pages;
    use crate::ui::settings::Preferences;
    use crate::ui::test_harness::{headless_app, read_text, run_command, said};
    use plurimus::testing::{character, composed_frame, press_key};

    /// The readings the first page draws, by their pinyin.
    fn drawn_pinyin(app: &App) -> Vec<String> {
        let pages = app.world().resource::<Pages>();
        let page = pages.get(0).expect("a page");
        syllables_over(&page.syllables, &page.drawn())
            .iter()
            .map(|syllable| syllable.pinyin.to_string())
            .collect()
    }

    fn is_pinyin_set(app: &App) -> bool {
        app.world().resource::<Preferences>().settings().pinyin
    }

    /// The key keeps the setting and lays the page out again with each
    /// character's pinyin, in the reading its word gives it, and again
    /// without.
    #[test]
    fn the_pinyin_key_keeps_the_setting_and_lays_out_readings() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        assert!(drawn_pinyin(&app).is_empty(), "pinyin before the key");

        press_key(&mut app, character('y'));
        assert!(is_pinyin_set(&app), "the setting was not kept");
        assert_eq!(
            drawn_pinyin(&app),
            ["jīn", "tiān", "tiān", "qì", "hěn", "hǎo"]
        );

        press_key(&mut app, character('y'));
        assert!(!is_pinyin_set(&app), "the setting was not cleared");
        assert!(drawn_pinyin(&app).is_empty(), "pinyin after the key");
    }

    /// In vertical text the setting still turns on, lays out no reading,
    /// and the reader is told where it shows.
    #[test]
    fn pinyin_turned_on_in_vertical_text_says_where_it_shows() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        run_command(&mut app, "orientation-toggle");

        press_key(&mut app, character('y'));
        assert!(is_pinyin_set(&app), "the setting was not kept");
        assert!(drawn_pinyin(&app).is_empty(), "pinyin in vertical text");
        assert_eq!(said(&app), Some("拼音只在橫排文字中顯示"));
    }

    /// The command steps through every choice and round again, keeping each
    /// and saying it, and the open card follows.
    #[test]
    fn the_card_reading_command_steps_through_the_choices() {
        let mut app = headless_app();
        read_text(&mut app, "天氣很好。");
        run_command(&mut app, "dictionary-toggle");
        for (reading, told, zhuyin, pinyin) in [
            (CardReading::Zhuyin, "卡片讀音：注音", true, false),
            (CardReading::Both, "卡片讀音：拼音和注音", true, true),
            (CardReading::None, "卡片讀音：無", false, false),
            (CardReading::Pinyin, "卡片讀音：拼音", false, true),
        ] {
            run_command(&mut app, "card-reading-next");
            let kept = app.world().resource::<Preferences>().settings();
            assert_eq!(kept.card_reading, reading);
            assert_eq!(said(&app), Some(told));
            let frame = composed_frame(&app);
            assert_eq!(frame.contains("ㄑ ㄧ ˋ"), zhuyin, "{reading:?}: {frame}");
            assert_eq!(frame.contains("tiān qì"), pinyin, "{reading:?}: {frame}");
        }
    }
}
