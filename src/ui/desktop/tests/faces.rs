//! The built-in faces: what each glyph is drawn from, and that every
//! character the reader is shown is in one of them.

use std::collections::BTreeSet;

use bevy_asset::{AssetId, Assets, Handle};
use bevy_ecs::hierarchy::Children;
use bevy_ecs::prelude::Entity;
use bevy_image::Image;
use bevy_input::keyboard::{Key, KeyCode};
use bevy_text::{Font, FontAtlasSet, FontSource, TextFont, TextLayoutInfo, TextSpan};
use bevy_ui::widget::Text;
use bevy_ui::{ComputedNode, Node, UiTransform};
use plurimus::terminal::CellSize;
use rust_i18n::t;
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use unicode_width::UnicodeWidthStr;

use super::{says, type_in_window, windowed};
use crate::client::settings::{FaceName, Setting};
use crate::common::command::other;
use crate::common::tests::i18n::{LOCALES, catalogue, literals, shipped_sources};
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::toast::{Kind, Toasts};
use crate::ui::desktop::faces::{self, Faces, SYMBOLS};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{change_setting, fixture_session, read_text, run_command, settle};

/// A window with the built-in faces, which a headless test leaves out,
/// started on `face`.
fn with_faces(face: FaceName) -> bevy_app::App {
    let mut session = fixture_session(None);
    (session.preferences.change(&Setting::Face(face))).expect("kept in no file");
    let mut app = windowed(session);
    faces::install(&mut app);
    settle(&mut app);
    app
}

/// A run of `text` set as the window sets a plain run.
fn spawn_run(app: &mut bevy_app::App, text: &str) -> Entity {
    let font = app.world().resource::<Faces>().source(false);
    app.world_mut()
        .spawn((
            Node::default(),
            Text::new(text),
            TextFont {
                font,
                ..TextFont::default()
            },
        ))
        .id()
}

/// The data of the face each glyph of `run` was drawn from.
fn drawn_from(app: &bevy_app::App, run: Entity) -> Vec<u32> {
    let atlases = app.world().resource::<FontAtlasSet>();
    let face_of = |texture: AssetId<Image>| {
        atlases
            .iter()
            .find(|(_, atlases)| atlases.iter().any(|atlas| atlas.texture.id() == texture))
            .map(|(key, _)| key.id)
    };
    let laid = app
        .world()
        .get::<TextLayoutInfo>(run)
        .expect("a run is laid out");
    laid.glyphs
        .iter()
        .filter_map(|glyph| face_of(glyph.atlas_info.texture))
        .collect()
}

/// The id a face's data is drawn under.
fn data_of(app: &bevy_app::App, face: &Handle<Font>) -> u32 {
    let fonts = app.world().resource::<Assets<Font>>();
    // The atlas keeps the low half of the id, as `FontAtlasKey` does.
    fonts.get(face).expect("a built-in face").data.id() as u32
}

/// In one run, a glyph the face started on lacks is drawn from the other
/// face, and one neither has from the symbols; one it has, from it.
#[test]
fn a_glyph_the_face_lacks_is_drawn_from_the_next() {
    for face in FaceName::ALL {
        let mut app = with_faces(face);
        let run = spawn_run(&mut app, "天⌄⏸🔊");
        settle(&mut app);
        settle(&mut app);

        let faces = app.world().resource::<Faces>();
        let (sarasa, symbols) = (&faces.sarasa.plain, &faces.symbols);
        let han = match face {
            FaceName::WenKai => &faces.wenkai.plain,
            FaceName::Sarasa => sarasa,
        };
        let expected = [han, sarasa, sarasa, symbols].map(|from| data_of(&app, from));
        assert_eq!(drawn_from(&app, run), expected, "{face:?}");
    }
}

/// Every character the reader is shown - the catalogues and the window's
/// literals - is in some built-in face, so none is drawn blank.
#[test]
fn every_character_shown_is_in_a_face() {
    let text = faces::loaded().expect("built in");
    let charmaps = [text.wenkai[0], text.sarasa[0], SYMBOLS]
        .map(|bytes| skrifa::FontRef::new(bytes).expect("a face").charmap());
    let mut shown = BTreeSet::new();
    for text in LOCALES
        .into_iter()
        .flat_map(|locale| catalogue(locale).into_values())
    {
        shown.extend(text.chars());
    }
    for (_, code) in shipped_sources("src/ui") {
        for line in code.lines() {
            shown.extend(literals(line).flat_map(str::chars));
        }
    }

    let missing: Vec<char> = shown
        .into_iter()
        .filter(|c| !c.is_control())
        .filter(|c| charmaps.iter().all(|charmap| charmap.map(*c).is_none()))
        .collect();
    assert!(missing.is_empty(), "in no face: {missing:?}");
}

/// An arrow the Settings' hints draw, a whole em in the face on a one-cell
/// grid, is drawn squeezed into its cell; text beside it is not.
#[test]
fn an_arrow_is_squeezed_into_its_cell_on_the_window() {
    let mut app = with_faces(FaceName::WenKai);
    run_command(&mut app, "settings-open");
    settle(&mut app);

    let world = app.world_mut();
    let mut runs = world.query::<(&Text, &UiTransform)>();
    let scales: Vec<(String, f32)> = runs
        .iter(world)
        .map(|(text, transform)| (text.0.clone(), transform.scale.x))
        .collect();
    let arrow = scales.iter().find(|(text, _)| text == "↑");
    assert!(
        arrow.is_some_and(|(_, scale)| (scale - 0.5).abs() < 0.001),
        "{scales:?}"
    );
    let plain = scales.iter().filter(|(text, _)| text.is_ascii());
    assert!(
        plain.clone().count() > 0
            && plain
                .into_iter()
                .all(|(_, scale)| (scale - 1.0).abs() < f32::EPSILON)
    );
}

/// What every run the window has said is set in.
fn said_in(app: &mut bevy_app::App) -> Vec<FontSource> {
    let world = app.world_mut();
    let mut runs = world.query::<&TextFont>();
    runs.iter(world).map(|run| run.font.clone()).collect()
}

/// The window's Settings offer its font, and the font chosen there is
/// what every run is said in again, at once.
#[test]
fn the_font_chosen_in_settings_is_drawn_at_once() {
    let mut app = with_faces(FaceName::WenKai);
    run_command(&mut app, "settings-open");
    settle(&mut app);
    assert!(says(&mut app, &t!("settings.face")), "no font row");
    let faces = app.world().resource::<Faces>();
    let wenkai = [faces.source(false), faces.source(true)];
    assert!(said_in(&mut app).iter().all(|run| wenkai.contains(run)));

    type_in_window(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    type_in_window(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    type_in_window(&mut app, Key::ArrowRight, KeyCode::ArrowRight);
    settle(&mut app);

    let faces = app.world().resource::<Faces>();
    let sarasa = [faces.source(false), faces.source(true)];
    assert_eq!(
        app.world().resource::<Preferences>().settings().face,
        FaceName::Sarasa
    );
    let said = said_in(&mut app);
    assert!(!said.is_empty() && said.iter().all(|run| sarasa.contains(run)));
    let run = spawn_run(&mut app, "天");
    settle(&mut app);
    settle(&mut app);
    let expected = data_of(&app, &app.world().resource::<Faces>().sarasa.plain);
    assert_eq!(drawn_from(&app, run), [expected]);
}

/// A message and what it offers are plurimus's own texts, which name no font
/// and so would be drawn in none: they are set in the window's, and stand in
/// the one chosen after.
#[test]
fn a_message_is_drawn_in_the_windows_font() {
    let mut app = with_faces(FaceName::WenKai);
    let fetch = *(app.world().resource::<Keys>().0)
        .binding_for(other::FETCH.name)
        .expect("a key fetches");
    let mut toasts = app.world_mut().resource_mut::<Toasts>();
    let told = toasts.stay(Kind::Warning, "沒有聲音");
    toasts.offer(told, fetch, "下載");
    settle(&mut app);

    for face in FaceName::ALL {
        change_setting(&mut app, &Setting::Face(face));
        settle(&mut app);

        let plain = app.world().resource::<Faces>().source(false);
        let drawn = lines(&mut app);
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &TextFont)>();
        // The offer has a cell of padding at either side.
        for (said, cells) in [("沒有聲音", 8.0), ("f 下載", 1.0 + 6.0 + 1.0)] {
            let width = (drawn.iter())
                .find(|(line, ..)| line == said)
                .map(|(.., width)| *width);
            assert_eq!(width, Some(cells), "{face:?} {said}");
            let set_in = (texts.iter(world))
                .find(|(text, _)| text.0 == said)
                .map(|(_, font)| &font.font);
            assert_eq!(set_in, Some(&plain), "{face:?} {said}");
        }
    }
}

/// Every text the window says, its spans joined on in order, how many it
/// has, and how many cells wide it is laid out.
fn lines(app: &mut bevy_app::App) -> Vec<(String, usize, f32)> {
    let cell = app.world().resource::<CellSize>().vec().x;
    let world = app.world_mut();
    let mut spans = world.query::<&TextSpan>();
    let mut texts = world.query::<(&Text, Option<&Children>, &ComputedNode)>();
    (texts.iter(world))
        .map(|(text, children, laid)| {
            let spans: Vec<_> = (children.into_iter().flatten())
                .filter_map(|span| spans.get(world, *span).ok())
                .collect();
            let joined = spans
                .iter()
                .fold(text.0.clone(), |line, span| line + &span.0);
            let width = laid.size.x * laid.inverse_scale_factor() / cell;
            (joined, spans.len(), width)
        })
        .collect()
}

/// A page in tone colours is a run or more a character, and each of its rows
/// one text: every glyph stands on the cell it would alone, in either face.
#[test]
fn a_toned_row_is_one_text_on_the_grid() {
    for face in FaceName::ALL {
        let mut app = with_faces(face);
        read_text(&mut app, "今天天氣很好。");
        change_setting(&mut app, &Setting::Tones(true));
        change_setting(&mut app, &Setting::Pinyin(true));
        settle(&mut app);
        settle(&mut app);

        let lines = lines(&mut app);
        for row in ["今   天   天  氣 很  好  。", "jīn tiān tiān qì hěn hǎo"] {
            let (_, spans, width) = (lines.iter().find(|(text, ..)| text == row))
                .unwrap_or_else(|| panic!("{row:?} is not one text of {lines:?}"));
            assert!(*spans > 2, "{row:?} is not in its tones' colours");
            #[expect(clippy::cast_precision_loss, reason = "a row of a few cells")]
            let cells = row.width() as f32;
            assert!((width - cells).abs() < 0.1, "{row:?} is {width} cells wide");
        }
    }
}

/// Both faces set every ASCII glyph half an em, which `Faces::fits` takes
/// without measuring.
#[test]
fn every_ascii_glyph_is_half_an_em() {
    let text = faces::loaded().expect("built in");
    for bytes in [text.wenkai[0], text.sarasa[0]] {
        let face = skrifa::FontRef::new(bytes).expect("a face");
        let (charmap, advances) = (
            face.charmap(),
            face.glyph_metrics(Size::new(1.0), LocationRef::default()),
        );
        for glyph in ' '..='~' {
            let advance = charmap.map(glyph).and_then(|id| advances.advance_width(id));
            let is_half = advance.is_some_and(|advance| (advance - 0.5).abs() < 0.01);
            assert!(is_half, "{glyph:?} advances {advance:?}");
        }
    }
}
