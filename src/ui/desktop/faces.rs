//! The faces the window draws in, built into the binary: LXGW `WenKai` Mono
//! TC and Sarasa Mono TC, which both set a Latin letter half an em and a
//! Han one a whole em, and Noto Sans Symbols 2 for the symbols neither has.
//! Their licences are beside them under `assets/fonts/`.

use std::sync::{Arc, LazyLock};

use bevy_app::{App, PostUpdate, Update};
use bevy_asset::{Assets, Handle};
use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::hierarchy::Children;
use bevy_ecs::prelude::{IntoScheduleConfigs, Query, Res, ResMut, Resource, With};
use bevy_text::{Font, FontSource, TextFont};
use bevy_ui::UiSystems;
use linebender_resource_handle::Blob;
use plurimus::widgets::Toast;
use skrifa::charmap::Charmap;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::{FontRef, MetadataProvider};

use crate::client::settings::FaceName;
use crate::ui::settings::Preferences;

pub(super) static WENKAI_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/wenkai/LXGWWenKaiMonoTC-Regular.ttf");
static WENKAI_MEDIUM: &[u8] =
    include_bytes!("../../../assets/fonts/wenkai/LXGWWenKaiMonoTC-Medium.ttf");
pub(super) static SARASA_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/sarasa/SarasaMonoTC-Regular.ttf");
static SARASA_BOLD: &[u8] = include_bytes!("../../../assets/fonts/sarasa/SarasaMonoTC-Bold.ttf");
pub(super) static SYMBOLS: &[u8] =
    include_bytes!("../../../assets/fonts/noto/NotoSansSymbols2-Regular.ttf");

/// A face's characters and how far each advances, in ems.
struct Measured {
    charmap: Charmap<'static>,
    advances: GlyphMetrics<'static>,
}

impl Measured {
    fn of(bytes: &'static [u8]) -> Self {
        let face = FontRef::new(bytes).expect("a built-in face reads");
        Self {
            charmap: face.charmap(),
            advances: face.glyph_metrics(Size::new(1.0), LocationRef::default()),
        }
    }

    fn advance(&self, glyph: char) -> Option<f32> {
        (self.charmap.map(glyph)).and_then(|id| self.advances.advance_width(id))
    }
}

/// The plain weights of `WenKai`, Sarasa and the symbols, measured once; a
/// bold weight advances as its plain one does.
static MEASURED: LazyLock<[Measured; 3]> =
    LazyLock::new(|| [WENKAI_REGULAR, SARASA_REGULAR, SYMBOLS].map(Measured::of));

/// A face's plain weight and the one bold text is set in.
#[derive(Debug, Default)]
pub(super) struct Weights {
    pub(super) plain: Handle<Font>,
    bold: Handle<Font>,
}

impl Weights {
    fn of(&self, is_bold: bool) -> Handle<Font> {
        if is_bold {
            self.bold.clone()
        } else {
            self.plain.clone()
        }
    }
}

/// The handles of every built-in face, and which the window draws in. A
/// headless test's are empty, so nothing is laid out in a face it never
/// reads.
#[derive(Debug, Default, Resource)]
pub(super) struct Faces {
    pub(super) wenkai: Weights,
    pub(super) sarasa: Weights,
    pub(super) symbols: Handle<Font>,
    chosen: FaceName,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, follow_the_setting);
    app.add_systems(PostUpdate, face_toasts.before(UiSystems::Content));
}

/// Every face, added to the app's fonts from the bytes in the binary.
pub(super) fn install(app: &mut App) {
    let faces = Faces::add(&mut app.world_mut().resource_mut::<Assets<Font>>());
    app.insert_resource(faces);
}

/// The window draws in the face the settings name, whenever the two
/// differ; the widgets are said again in it, as for a theme.
fn follow_the_setting(preferences: Res<Preferences>, mut faces: ResMut<Faces>) {
    let chosen = preferences.settings().face;
    if faces.chosen != chosen {
        faces.chosen = chosen;
    }
}

/// Sets a toast's message and its action in the chosen face. They are
/// plurimus's texts, which name no font, and bevy, built here without one of
/// its own, draws those as nothing.
fn face_toasts(
    faces: Res<Faces>,
    toasts: Query<Ref<Children>, With<Toast>>,
    mut fonts: Query<&mut TextFont>,
) {
    for parts in &toasts {
        if !faces.is_changed() && !parts.is_changed() {
            continue;
        }
        for &part in &parts {
            if let Ok(mut font) = fonts.get_mut(part) {
                font.font = faces.source(false);
            }
        }
    }
}

impl Faces {
    fn add(fonts: &mut Assets<Font>) -> Self {
        let mut add = |bytes: &'static [u8]| {
            fonts.add(Font {
                data: Blob::new(Arc::new(bytes)),
                alias: String::new(),
            })
        };
        Self {
            wenkai: Weights {
                plain: add(WENKAI_REGULAR),
                bold: add(WENKAI_MEDIUM),
            },
            sarasa: Weights {
                plain: add(SARASA_REGULAR),
                bold: add(SARASA_BOLD),
            },
            symbols: add(SYMBOLS),
            chosen: FaceName::default(),
        }
    }

    /// What a run is set in: the chosen face, then the other face for a
    /// glyph it lacks, then the symbols.
    pub(super) fn source(&self, is_bold: bool) -> FontSource {
        let (chosen, other) = match self.chosen {
            FaceName::WenKai => (&self.wenkai, &self.sarasa),
            FaceName::Sarasa => (&self.sarasa, &self.wenkai),
        };
        FontSource::list([chosen.of(is_bold), other.of(is_bold), self.symbols.clone()])
    }

    /// Whether `symbol` advances as far as its `cells` on the grid, half an
    /// em each, drawn as [`Faces::source`] draws it. One no face has does
    /// not.
    pub(super) fn fits(&self, symbol: &str, cells: usize) -> bool {
        // Both text faces set ASCII half an em, as a test checks.
        if symbol.is_ascii() {
            return symbol.len() == cells;
        }
        self.advance(symbol)
            .is_some_and(|advance| (advance - ems(cells)).abs() < 0.01)
    }

    /// The faces' measures, in the order [`Faces::source`] tries them.
    fn measured(&self) -> [&'static Measured; 3] {
        let [wenkai, sarasa, symbols] = &*MEASURED;
        match self.chosen {
            FaceName::WenKai => [wenkai, sarasa, symbols],
            FaceName::Sarasa => [sarasa, wenkai, symbols],
        }
    }

    /// Whether the chosen face has all of `symbol`.
    pub(super) fn is_chosen(&self, symbol: &str) -> bool {
        let [chosen, ..] = self.measured();
        symbol.is_ascii() || (symbol.chars()).all(|glyph| chosen.charmap.map(glyph).is_some())
    }

    /// How far `symbol` advances, in ems, drawn as [`Faces::source`] draws
    /// it; nothing where no face has one of its glyphs.
    pub(super) fn advance(&self, symbol: &str) -> Option<f32> {
        let order = self.measured();
        symbol.chars().try_fold(0.0, |sum, glyph| {
            let advance = order.iter().find_map(|face| face.advance(glyph))?;
            Some(sum + advance)
        })
    }
}

/// How wide `cells` of the grid are, in ems.
pub(super) fn ems(cells: usize) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a cell count is one or two")]
    let cells = cells as f32;
    cells / 2.0
}
