//! The files of the two text faces: in the binary where they were beside the
//! source it was built from, as they are for a release and in a clone, and
//! else in the font pack, which the package on crates.io leaves to be fetched.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;
use std::thread;

use rust_i18n::t;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::client::fetch::{FONTS, Fetchable};
use crate::client::paths::data_dir;

/// What the pack calls each face, which is where it is under `assets/fonts/`,
/// in the order [`TextFaces::of`] takes them.
const NAMES: [&str; 4] = [
    "wenkai/LXGWWenKaiMonoTC-Regular.ttf",
    "wenkai/LXGWWenKaiMonoTC-Medium.ttf",
    "sarasa/SarasaMonoTC-Regular.ttf",
    "sarasa/SarasaMonoTC-Bold.ttf",
];

/// The bytes of both text faces, each its plain weight and then its bold.
#[derive(Clone, Copy)]
pub(in crate::ui::desktop) struct TextFaces {
    pub(in crate::ui::desktop) wenkai: [&'static [u8]; 2],
    pub(in crate::ui::desktop) sarasa: [&'static [u8]; 2],
}

#[cfg(built_in_faces)]
static BUILT_IN: Option<TextFaces> = Some(TextFaces::of([
    include_bytes!("../../../../assets/fonts/wenkai/LXGWWenKaiMonoTC-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/wenkai/LXGWWenKaiMonoTC-Medium.ttf"),
    include_bytes!("../../../../assets/fonts/sarasa/SarasaMonoTC-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/sarasa/SarasaMonoTC-Bold.ttf"),
]));
#[cfg(not(built_in_faces))]
static BUILT_IN: Option<TextFaces> = None;

static LOADED: LazyLock<Result<TextFaces, String>> =
    LazyLock::new(|| BUILT_IN.map_or_else(|| TextFaces::read(&FONTS.under(&data_dir())), Ok));

/// The text faces, read the first time they are asked for: those built in, or
/// else the fetched pack's.
///
/// # Errors
///
/// None are built in, and the pack is not there or does not read, said with its
/// path and what fetches it.
pub(in crate::ui::desktop) fn loaded() -> Result<&'static TextFaces, String> {
    LOADED.as_ref().map_err(Clone::clone)
}

impl TextFaces {
    const fn of([wenkai, wenkai_bold, sarasa, sarasa_bold]: [&'static [u8]; 4]) -> Self {
        Self {
            wenkai: [wenkai, wenkai_bold],
            sarasa: [sarasa, sarasa_bold],
        }
    }

    /// The faces of the pack at `path`, kept for as long as the program runs.
    /// Each is unpacked on a thread of its own: together they are 59 MB, which
    /// the window waits for.
    fn read(path: &Path) -> Result<Self, String> {
        let refused = |why: ZipError| {
            t!(
                "window.fonts-unread",
                path = path.display(),
                error = why,
                command = Fetchable::Fonts.fetch_line()
            )
            .into_owned()
        };
        let [wenkai, wenkai_bold, sarasa, sarasa_bold] = thread::scope(|scope| {
            NAMES
                .map(|name| scope.spawn(move || unpacked(path, name)))
                .map(|face| face.join().expect("unpacking a face does not panic"))
        })
        .map(|face| face.map_err(refused));
        Ok(Self::of([wenkai?, wenkai_bold?, sarasa?, sarasa_bold?]))
    }
}

/// What the pack at `path` holds under `name`, checked against the checksum
/// beside it.
fn unpacked(path: &Path, name: &str) -> Result<&'static [u8], ZipError> {
    let mut pack = ZipArchive::new(File::open(path)?)?;
    let mut bytes = Vec::new();
    pack.by_name(name)?.read_to_end(&mut bytes)?;
    Ok(bytes.leak())
}

#[cfg(test)]
mod tests;
