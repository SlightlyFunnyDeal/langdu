//! The text faces in the binary, and out of a pack.

use std::fs;
use std::path::{Path, PathBuf};

use zip::CompressionMethod;

use super::{BUILT_IN, NAMES, TextFaces};
use crate::client::fetch::FONTS;
use crate::client::fixtures::{pack_of, temp_dir};

/// A pack holding `names`, each file's text its own name.
fn named(dir: &str, names: &[&'static str]) -> PathBuf {
    let files: Vec<_> = names.iter().map(|name| (*name, name.as_bytes())).collect();
    pack_of(dir, CompressionMethod::Deflated, &files)
}

/// A clone builds its faces in, so a release, which is built from one, needs
/// no download; and each is the file the pack holds under the name in its
/// place.
#[test]
fn a_clone_builds_in_the_faces_a_pack_holds() {
    let built_in = BUILT_IN.expect("the faces are under assets/fonts");
    let faces = [built_in.wenkai, built_in.sarasa];
    let fonts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    for (name, face) in NAMES.into_iter().zip(faces.into_iter().flatten()) {
        let file = fs::read(fonts.join(name)).expect("the file");
        assert!(file == face, "{name} is not what is built in");
    }
}

/// The pack released holds the faces built in, so the window draws the same
/// either way: a face changed here needs a new pack.
#[test]
#[ignore = "needs the font pack fetched"]
fn the_released_pack_holds_the_faces_built_in() {
    let pack = FONTS.under(Path::new(env!("CARGO_MANIFEST_DIR")));

    let fetched = TextFaces::read(&pack).expect("run `langdu fetch fonts`");

    let built_in = BUILT_IN.expect("the faces are under assets/fonts");
    assert!(fetched.wenkai == built_in.wenkai, "WenKai differs");
    assert!(fetched.sarasa == built_in.sarasa, "Sarasa differs");
}

/// Each face of a pack is read into its own place.
#[test]
fn a_pack_gives_each_face() {
    let path = named("fonts-whole", &NAMES);

    let read = TextFaces::read(&path).expect("it reads");

    let faces = [read.wenkai, read.sarasa];
    let said = faces.into_iter().flatten().map(str::from_utf8);
    assert!(said.eq(NAMES.map(Ok)));
}

/// A pack that is not there, one cut short, one with a face damaged and one
/// lacking a face are each refused, naming the pack and what fetches it again.
#[test]
fn a_pack_that_does_not_read_is_refused() {
    let absent = temp_dir("fonts-absent").join("fonts.zip");
    let lacking = named("fonts-lacking", &NAMES[..3]);
    let short = named("fonts-short", &NAMES);
    let whole = fs::read(&short).expect("the pack");
    fs::write(&short, &whole[..whole.len() / 2]).expect("cut short");
    let damaged = named("fonts-damaged", &NAMES);
    let mut bytes = fs::read(&damaged).expect("the pack");
    // The first entry's data follows its 30-byte header and its name.
    bytes[30 + NAMES[0].len() + 4] ^= 0xff;
    fs::write(&damaged, bytes).expect("damaged");

    for path in [absent, lacking, short, damaged] {
        let why = TextFaces::read(&path).err().expect("it is refused");
        assert!(why.contains(&path.display().to_string()), "{why}");
        assert!(why.contains("langdu fetch fonts"), "{why}");
    }
}
