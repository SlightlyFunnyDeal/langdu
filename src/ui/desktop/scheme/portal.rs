//! What a Linux desktop prefers, as its XDG portal says it, since winit
//! reports nothing there. It is asked again as the window gains the focus,
//! which is how a change made in the desktop's settings is seen.

use std::process::Command;
use std::sync::mpsc::TryRecvError;

use bevy_app::{App, PostUpdate, PreUpdate};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Res, ResMut, Resource, Single, With};
use bevy_window::{PrimaryWindow, Window, WindowFocused, WindowTheme};

use crate::ui::queue::tasks::Owed;
use crate::ui::settings::Preferences;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, dress_the_title_bar);
}

/// Asks the desktop now, and from now on. Apart from [`plugin`], so that no
/// test follows the desktop it runs on.
pub fn ask(app: &mut App) {
    follow(app, portal_prefers);
}

/// Asks by `asks` at once, so that the answer has the renderer's start-up to
/// come in, and as the window gains the focus. No frame waits for it.
fn follow(app: &mut App, asks: fn() -> Option<WindowTheme>) {
    let mut desktop = Desktop { asks, asked: None };
    desktop.ask();
    app.insert_resource(desktop);
    app.add_systems(PreUpdate, follow_desktop);
}

/// How the desktop is asked what it prefers, and the asking still out, if
/// one is.
#[derive(Resource)]
struct Desktop {
    asks: fn() -> Option<WindowTheme>,
    asked: Option<Owed<Option<WindowTheme>>>,
}

impl Desktop {
    /// Asks on a thread of its own, unless the last asking is still out.
    fn ask(&mut self) {
        if self.asked.is_none() {
            self.asked = Owed::spawn("langdu-scheme", self.asks)
                .inspect_err(|why| tracing::warn!(%why, "no thread to ask the desktop's scheme on"))
                .ok();
        }
    }

    /// What the desktop has answered since the last look, if it said
    /// anything.
    fn heard(&mut self) -> Option<WindowTheme> {
        let answer = self.asked.as_ref()?.heard();
        if answer != Err(TryRecvError::Empty) {
            self.asked = None;
        }
        answer.ok().flatten()
    }
}

/// Takes what the desktop answers, and asks again as the window gains the
/// focus. No answer leaves the look as it was.
fn follow_desktop(
    mut focus: MessageReader<WindowFocused>,
    mut desktop: ResMut<Desktop>,
    mut preferences: ResMut<Preferences>,
) {
    if let Some(prefers) = desktop.heard() {
        Preferences::see_desktop(&mut preferences, prefers);
    }
    if focus.read().last().is_some_and(|it| it.focused) {
        desktop.ask();
    }
}

/// Colours the title bar as the page is, whether `auto` came to that or the
/// reader picked it. Left alone, winit asks the portal itself, once: its bar
/// would not turn with the page, and is light where no preference is stated.
fn dress_the_title_bar(
    preferences: Res<Preferences>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    let drawn = Some(preferences.theme_in_window());
    if window.window_theme != drawn {
        window.window_theme = drawn;
    }
}

/// What the portal says, or nothing where there is no portal, no `dbus-send`
/// or no answer within a second.
///
/// winit's own title bar asks by the same command. `Read` is deprecated for
/// `ReadOne`, which the portal of Ubuntu 22.04 does not have.
fn portal_prefers() -> Option<WindowTheme> {
    let answer = Command::new("dbus-send")
        .args([
            "--session",
            "--reply-timeout=1000",
            "--print-reply=literal",
            "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings.Read",
            "string:org.freedesktop.appearance",
            "string:color-scheme",
        ])
        .output()
        .ok()?;
    scheme_in(&String::from_utf8_lossy(&answer.stdout))
}

/// The scheme named by the number `answer` ends with: 2 prefers light, and 1
/// dark. Any other states no preference, as GNOME's Light does with 0, and is
/// drawn dark.
fn scheme_in(answer: &str) -> Option<WindowTheme> {
    let number: u32 = answer.split_whitespace().next_back()?.parse().ok()?;
    Some(match number {
        2 => WindowTheme::Light,
        _ => WindowTheme::Dark,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use bevy_ecs::prelude::Entity;

    use super::*;
    use crate::client::settings::{Setting, ThemeName};
    use crate::ui::chrome::theme::Palette;
    use crate::ui::desktop::tests::scheme::{dark, in_a_window, light};
    use crate::ui::test_harness::change_setting;

    /// A window whose desktop is asked by `asks`.
    fn asking(asks: fn() -> Option<WindowTheme>) -> App {
        let mut app = App::new();
        app.add_message::<WindowFocused>();
        app.insert_resource(in_a_window());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        plugin(&mut app);
        follow(&mut app, asks);
        app
    }

    /// Runs frames until nothing asked is still out.
    fn hear(app: &mut App) {
        for _ in 0..5000 {
            app.update();
            if app.world().resource::<Desktop>().asked.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the desktop never answered");
    }

    fn focus(app: &mut App, focused: bool) {
        let window = Entity::PLACEHOLDER;
        app.world_mut()
            .write_message(WindowFocused { window, focused });
        app.update();
    }

    fn palette(app: &App) -> Palette {
        app.world().resource::<Preferences>().palette()
    }

    /// As `dbus-send` prints what `Read` wraps twice.
    #[test]
    fn the_portal_s_answer_is_the_number_it_ends_with() {
        let said =
            |number: &str| scheme_in(&format!("   variant       variant          {number}\n"));

        assert_eq!(said("uint32 2"), Some(WindowTheme::Light));
        assert_eq!(said("uint32 1"), Some(WindowTheme::Dark));
        assert_eq!(said("uint32 0"), Some(WindowTheme::Dark), "no preference");
        assert_eq!(said("uint32 7"), Some(WindowTheme::Dark), "one added later");
        assert_eq!(said("string light"), None);
        assert_eq!(scheme_in(""), None);
    }

    /// It is asked at once, and again as the window gains the focus, not as
    /// it loses it.
    #[test]
    fn the_desktop_is_asked_at_start_and_on_coming_back() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let mut app = asking(|| {
            let is_first = ASKED.fetch_add(1, Ordering::SeqCst) == 0;
            Some(if is_first {
                WindowTheme::Light
            } else {
                WindowTheme::Dark
            })
        });
        hear(&mut app);
        assert_eq!(palette(&app), light());

        focus(&mut app, false);
        hear(&mut app);
        assert_eq!(palette(&app), light(), "asked as the window was left");

        focus(&mut app, true);
        hear(&mut app);
        assert_eq!(palette(&app), dark());
    }

    /// The bar turns with the page, and a look the reader picks colours it
    /// over whatever the desktop prefers: on GNOME, whose Light states no
    /// preference, a light page is a picked one.
    #[test]
    fn the_title_bar_is_the_look_drawn() {
        let title_bar = |app: &mut App| {
            let mut windows = app.world_mut().query::<&Window>();
            let window = windows.single(app.world()).expect("one window");
            window.window_theme.expect("a look")
        };
        let followed_then_picked = |asks, picked| {
            let mut app = asking(asks);
            hear(&mut app);
            let followed = title_bar(&mut app);
            change_setting(&mut app, &Setting::Theme(picked));
            (followed, title_bar(&mut app))
        };

        assert_eq!(
            followed_then_picked(|| Some(WindowTheme::Light), ThemeName::Dark),
            (WindowTheme::Light, WindowTheme::Dark)
        );
        assert_eq!(
            followed_then_picked(|| Some(WindowTheme::Dark), ThemeName::Light),
            (WindowTheme::Dark, WindowTheme::Light)
        );
    }

    /// A portal that stops answering leaves the last look it gave.
    #[test]
    fn no_answer_leaves_the_look_as_it_was() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        let mut app =
            asking(|| (ASKED.fetch_add(1, Ordering::SeqCst) == 0).then_some(WindowTheme::Light));
        hear(&mut app);

        focus(&mut app, true);
        hear(&mut app);

        assert_eq!(ASKED.load(Ordering::SeqCst), 2);
        assert_eq!(palette(&app), light());
    }

    /// A portal slow to answer is not asked again each time the window gains
    /// the focus meanwhile.
    #[test]
    fn an_asking_still_out_is_not_asked_over() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        static SLOW: Mutex<()> = Mutex::new(());
        let slow = SLOW.lock().expect("held by this test alone");
        let mut app = asking(|| {
            ASKED.fetch_add(1, Ordering::SeqCst);
            drop(SLOW.lock());
            None
        });

        focus(&mut app, true);
        focus(&mut app, true);
        drop(slow);
        hear(&mut app);

        assert_eq!(ASKED.load(Ordering::SeqCst), 1);
    }
}
