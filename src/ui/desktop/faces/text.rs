//! The files of the two text faces: in the binary where they were beside the
//! source it was built from, as they are for a release and in a clone, and
//! else in the font pack, which the package on crates.io leaves to be fetched.

use std::fmt::Display;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::OnceLock;
use std::thread;

use rust_i18n::t;
use zip::ZipArchive;

use crate::client::fetch::Fetchable;
use crate::client::paths::{FONT_PACK, in_data};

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

static LOADED: OnceLock<TextFaces> = OnceLock::new();

/// The text faces, read the first time they are asked for: those built in, or
/// else the fetched pack's.
///
/// # Errors
///
/// None are built in, and the pack is not there or does not read, said with its
/// path and what fetches it.
pub(in crate::ui::desktop) fn loaded() -> Result<&'static TextFaces, String> {
    if let Some(loaded) = LOADED.get() {
        return Ok(loaded);
    }
    let faces = BUILT_IN.map_or_else(|| TextFaces::read(&in_data(FONT_PACK)), Ok)?;
    Ok(LOADED.get_or_init(|| faces))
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
        let refused = |why: &dyn Display| {
            t!(
                "window.fonts-unread",
                path = path.display(),
                error = why,
                command = Fetchable::Fonts.fetch_line()
            )
            .into_owned()
        };
        let bytes = fs::read(path).map_err(|why| refused(&why))?;
        let pack = ZipArchive::new(Cursor::new(&bytes[..])).map_err(|why| refused(&why))?;
        let unpacked = thread::scope(|scope| {
            NAMES
                .map(|name| {
                    let pack = pack.clone();
                    scope.spawn(move || unpacked(pack, name))
                })
                .map(|face| face.join().expect("unpacking a face does not panic"))
        });
        let mut faces = [&[][..]; 4];
        for (face, unpacked) in faces.iter_mut().zip(unpacked) {
            *face = unpacked.map_err(|why| refused(&why))?.leak();
        }
        Ok(Self::of(faces))
    }
}

/// What `pack` holds under `name`, checked against the checksum beside it.
fn unpacked(mut pack: ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, String> {
    let mut entry = pack.by_name(name).map_err(|why| format!("{name}: {why}"))?;
    let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    entry
        .read_to_end(&mut bytes)
        .map_err(|why| format!("{name}: {why}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
