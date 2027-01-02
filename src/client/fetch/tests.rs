//! Fetching against a server on this machine, which answers ranges or not
//! as a test asks.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::contents::Published;
use super::download::{Watch, agent, hex};
use super::manifest::{self, KOKORO_FILES_DIR, PRIMETTS_FILES_DIR};
use super::run::Run;
use super::{Fetchable, Fetched, convert, onnx};
use crate::client::fixtures::temp_dir;
use crate::client::voice::{KOKORO_WEIGHTS, PRIMETTS_WEIGHTS};
use server::{Ranges, serve};

mod progress;
mod server;

/// [`super::download::download`], neither stopped nor followed.
fn download(agent: &ureq::Agent, url: &str, to: &Path, pin: Option<&str>) -> Result<bool, String> {
    let watch = Watch {
        stop: &AtomicBool::default(),
        told: &mut |_| (),
    };
    super::download::download(agent, url, to, pin, watch)
}

/// What `run` said it did into `dir`, how far it got left out.
fn said_of(dir: &Path, run: impl FnOnce(&mut Run<'_>) -> Result<(), String>) -> Vec<Fetched> {
    let mut said = Vec::new();
    let mut say = |did| said.push(did);
    run(&mut Run::new(dir, 1, &AtomicBool::default(), &mut say)).expect("fetched");
    said.retain(|did| !matches!(did, Fetched::Arriving(_)));
    said
}

/// Enough bytes to be cut in half, each one telling where it sat.
fn payload() -> Vec<u8> {
    (0..4096_u32).map(|at| (at % 251) as u8).collect()
}

#[test]
fn a_download_lands_whole_and_is_not_fetched_twice() {
    let (url, asked) = serve(payload(), Ranges::Honoured);
    let dir = temp_dir("fetch-whole");
    let to = dir.join("deep/file.bin");

    assert!(download(&agent(), &url, &to, None).expect("a download"));
    assert!(!download(&agent(), &url, &to, None).expect("present already"));

    assert_eq!(fs::read(&to).expect("the file"), payload());
    assert_eq!(
        asked.lock().expect("the record").len(),
        1,
        "it was fetched twice"
    );
    let _ = fs::remove_dir_all(dir);
}

/// A part of a file left by a download cut short: resumed from where it
/// stopped, as a checkpoint of gigabytes needs, or asked for whole again
/// where the part or the answer cannot be trusted.
#[test]
fn a_part_left_behind_resumes_or_starts_over() {
    let cut = || payload()[..1000].to_vec();
    // Each row's part, and the start of each range asked for, `None` for the
    // whole file.
    let rows: [(&str, Ranges, Vec<u8>, &[Option<usize>]); 6] = [
        ("cut-short", Ranges::Honoured, cut(), &[Some(1000)]),
        // Asked for as stored, though its server would compress it.
        ("compressed", Ranges::Compressed, cut(), &[Some(1000)]),
        // Answered from another byte than the one asked: not appended.
        ("misplaced", Ranges::Misplaced, cut(), &[Some(1000), None]),
        // Longer than the file, so not kept as the file.
        (
            "overlong",
            Ranges::Honoured,
            vec![0xFF; 5000],
            &[Some(5000), None],
        ),
        // As long as the file: it is the file.
        ("held", Ranges::Honoured, payload(), &[Some(4096)]),
        // Sent whole again, and taken at its word.
        (
            "ignored",
            Ranges::Ignored,
            b"not the start of it".to_vec(),
            &[Some(19)],
        ),
    ];
    for (case, ranges, part, expected) in rows {
        let (url, asked) = serve(payload(), ranges);
        let dir = temp_dir(&format!("fetch-{case}"));
        let to = dir.join("file.bin");
        fs::create_dir_all(&dir).expect("the directory");
        fs::write(dir.join("file.bin.part"), part).expect("a part");
        download(&agent(), &url, &to, None).expect("a download");
        assert_eq!(fs::read(&to).expect("the file"), payload(), "{case}");
        assert!(
            !dir.join("file.bin.part").exists(),
            "{case}: the part was left"
        );
        let expected: Vec<Option<String>> = expected
            .iter()
            .map(|from| from.map(|from| format!("bytes={from}-")))
            .collect();
        assert_eq!(*asked.lock().expect("the record"), expected, "{case}");
        let _ = fs::remove_dir_all(dir);
    }
}

/// A file its publisher writes again each night is not resumed: the part
/// left is of yesterday's file, and the rest of today's would not fit it.
#[test]
fn a_file_written_again_in_place_starts_over() {
    let (url, asked) = serve(payload(), Ranges::Honoured);
    let dir = temp_dir("fetch-rewritten");
    fs::create_dir_all(dir.join("voice")).expect("the directory");
    fs::write(dir.join("voice/voice.pth.part"), [0xFF; 1000]).expect("a part");

    said_of(&dir, |run| run.fetch_rewritten(&[published(url)]));

    assert_eq!(
        fs::read(dir.join("voice/voice.pth")).expect("the file"),
        payload()
    );
    assert_eq!(asked.lock().expect("the record").as_slice(), [None]);
    let _ = fs::remove_dir_all(dir);
}

/// The SHA-256 of `bytes`, as a manifest pins it.
fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(bytes))
}

/// FIPS 180-4's own example, some of whose bytes start with a zero.
#[test]
fn a_digest_is_written_as_a_manifest_pins_it() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// A pinned download is kept when its bytes are the ones pinned, resumed
/// or not.
#[test]
fn a_pinned_download_that_matches_is_kept() {
    let (url, _) = serve(payload(), Ranges::Honoured);
    let dir = temp_dir("fetch-pinned");
    let to = dir.join("file.bin");
    let pin = sha256(&payload());
    fs::create_dir_all(&dir).expect("the directory");
    fs::write(dir.join("file.bin.part"), &payload()[..1000]).expect("a part");

    download(&agent(), &url, &to, Some(&pin)).expect("a download");

    assert_eq!(fs::read(&to).expect("the file"), payload());
    let _ = fs::remove_dir_all(dir);
}

/// A pinned download whose bytes are another file's is refused, naming
/// both digests, and nothing of it is left to resume.
#[test]
fn a_pinned_download_that_differs_is_refused_and_let_go_of() {
    let (url, _) = serve(payload(), Ranges::Honoured);
    let dir = temp_dir("fetch-pin-differs");
    let to = dir.join("file.bin");
    let pin = sha256(b"another file");

    let refused = download(&agent(), &url, &to, Some(&pin)).expect_err("refused");

    assert!(
        refused.contains(&pin) && refused.contains(&sha256(&payload())),
        "{refused}"
    );
    assert!(!to.exists(), "the file was kept");
    assert!(!dir.join("file.bin.part").exists(), "the part was left");
    let _ = fs::remove_dir_all(dir);
}

/// A checkpoint of two tensors, one of floats and one of integers, under
/// the nested names a published one has.
const CHECKPOINT: &[u8] = include_bytes!("../../../tests/fixtures/checkpoint.pth");

/// How many tensors Kokoro's checkpoint holds.
const KOKORO_TENSORS: usize = 548;
const PRIMETTS_TENSORS: usize = 294;

fn published(url: String) -> manifest::File {
    manifest::File {
        url: url.leak(),
        dir: "voice",
        name: "voice.pth",
        bytes: 4096,
        sha256: None,
    }
}

#[test]
fn a_checkpoint_is_kept_as_safetensors_and_let_go_of() {
    let (url, _) = serve(CHECKPOINT.to_vec(), Ranges::Honoured);
    let dir = temp_dir("fetch-converted");
    let checkpoint = published(url);
    let to = dir.join("voice/model.safetensors");
    let weights = Published {
        file: &checkpoint,
        kept_as: KOKORO_WEIGHTS,
        rewrite: convert::write_safetensors,
    };

    let said = said_of(&dir, |run| run.fetch_converted(&weights));

    let bytes = fs::read(&to).expect("the weights");
    let weights = safetensors::SafeTensors::deserialize(&bytes).expect("safetensors");
    let weight = weights
        .tensor("net.module.layer.weight")
        .expect("the floats");
    assert_eq!(weight.shape(), [2, 3]);
    assert_eq!(weight.dtype(), safetensors::Dtype::F32);
    let floats: Vec<f32> = weight
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|four| f32::from_le_bytes(*four))
        .collect();
    assert_eq!(floats, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    let count = weights.tensor("net.module.layer.count").expect("the count");
    assert_eq!(count.dtype(), safetensors::Dtype::I64);
    assert_eq!(count.data(), 3_i64.to_le_bytes());
    assert!(!checkpoint.under(&dir).exists(), "the checkpoint was kept");
    assert_eq!(said, [Fetched::Downloaded(to)]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn weights_already_converted_are_not_fetched_again() {
    let (url, asked) = serve(CHECKPOINT.to_vec(), Ranges::Honoured);
    let dir = temp_dir("fetch-converted-present");
    let to = dir.join("voice/model.safetensors");
    fs::create_dir_all(dir.join("voice")).expect("the directory");
    fs::write(&to, b"weights").expect("the weights");
    let weights = Published {
        file: &published(url),
        kept_as: KOKORO_WEIGHTS,
        rewrite: convert::write_safetensors,
    };

    let said = said_of(&dir, |run| run.fetch_converted(&weights));

    assert_eq!(said, [Fetched::Present(to)]);
    assert!(asked.lock().expect("the record").is_empty());
    let _ = fs::remove_dir_all(dir);
}

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn kokoro_is_converted_whole() {
    let weights = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(KOKORO_FILES_DIR)
        .join(KOKORO_WEIGHTS);
    let bytes = fs::read(&weights).expect("the weights");
    let held = safetensors::SafeTensors::deserialize(&bytes).expect("safetensors");
    assert_eq!(held.len(), KOKORO_TENSORS);
}

#[test]
fn an_onnx_model_is_kept_as_its_weights_under_their_module_names() {
    let (url, _) = serve(onnx::tests::folded_model(), Ranges::Honoured);
    let dir = temp_dir("fetch-onnx");
    let model = published(url);
    let to = dir.join("voice/model.safetensors");
    let weights = Published {
        file: &model,
        kept_as: PRIMETTS_WEIGHTS,
        rewrite: convert::write_onnx_weights,
    };

    said_of(&dir, |run| run.fetch_converted(&weights));

    let bytes = fs::read(&to).expect("the weights");
    let held = safetensors::SafeTensors::deserialize(&bytes).expect("safetensors");
    let weight = held.tensor("dec.pre.weight").expect("the folded weight");
    assert_eq!(weight.shape(), [1, 2]);
    assert_eq!(
        weight.data(),
        [1.0_f32.to_le_bytes(), 2.0_f32.to_le_bytes()].concat()
    );
    assert_eq!(held.len(), 3);
    assert!(!model.under(&dir).exists(), "the model was kept");
    let _ = fs::remove_dir_all(dir);
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn primetts_is_converted_whole() {
    let weights = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(PRIMETTS_FILES_DIR)
        .join(PRIMETTS_WEIGHTS);
    let bytes = fs::read(&weights).expect("the weights");
    let held = safetensors::SafeTensors::deserialize(&bytes).expect("safetensors");
    assert_eq!(held.len(), PRIMETTS_TENSORS);
    assert!(held.names().iter().all(|name| !name.starts_with("onnx::")));
}

/// A pinned file already in place that is not the release pinned, as a pin
/// bump leaves it, is fetched again; one that is the release is left.
#[test]
fn a_present_file_no_longer_pinned_is_fetched_again() {
    let (url, asked) = serve(payload(), Ranges::Honoured);
    let dir = temp_dir("fetch-pin-bumped");
    let to = dir.join("file.bin");
    fs::create_dir_all(&dir).expect("the directory");
    fs::write(&to, b"last release").expect("an older release");
    let pin = sha256(&payload());

    assert!(download(&agent(), &url, &to, Some(&pin)).expect("a download"));
    assert_eq!(fs::read(&to).expect("the file"), payload());
    assert!(!download(&agent(), &url, &to, Some(&pin)).expect("present"));
    assert_eq!(asked.lock().expect("the record").len(), 1, "fetched once");
    let _ = fs::remove_dir_all(dir);
}

/// A file the reader's own browser downloaded is listed as a fetch would list
/// it, by the name it is published under.
#[test]
fn a_file_is_known_by_the_name_it_is_published_under() {
    let known = Fetchable::publishing("stardict-dingfubao.ddbc.zip");
    assert_eq!(known, Some(Fetchable::Dingfubao));
    let called = known
        .and_then(Fetchable::naming)
        .and_then(|naming| naming.name);
    assert_eq!(called, Fetchable::Dingfubao.dictionary_name());
    assert_eq!(Fetchable::publishing("mine.zip"), None);
}

/// The five fetched `StarDict` archives, as `langdu fetch` leaves them under
/// `data/stardict/`: each compiles whole under its name, credited.
#[test]
#[ignore = "needs the five StarDicts fetched"]
fn the_fetched_stardicts_compile_whole() {
    use crate::client::shelf::{Shelving, details, shelve};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = temp_dir("stardicts-whole");
    let fetched = [
        (Fetchable::Soothill, 16_792),
        (Fetchable::Dingfubao, 31_366),
        (Fetchable::Nanshan, 3_218),
        (Fetchable::Dharmaraksa, 3_319),
        (Fetchable::Kangxi, 46_814),
    ];
    let config = scratch.join("config.toml");
    let mut shelf = Vec::new();
    for (what, entries) in fetched {
        let (archive, naming) = what.shelved_from(root).expect("a dictionary");
        let shelving =
            shelve(&archive, naming, &mut shelf, &config, &scratch).expect("it compiles");
        let Shelving::Added(added) = shelving else {
            panic!("{what:?} was not added: {shelving:?}");
        };
        assert_eq!(Some(added.name.as_str()), naming.name, "{what:?}");
        assert_eq!(added.entries, entries, "{what:?}");
        assert!(
            details(&added.row(None), &scratch)
                .and_then(|details| details.credit)
                .is_some(),
            "{what:?} is credited"
        );
    }
    let _ = fs::remove_dir_all(scratch);
}

/// The seven fetched term lists, as `langdu fetch` leaves them under
/// `data/terms/`: each compiles to as many entries as its file has
/// headwords with something to say, named and credited.
#[test]
#[ignore = "needs the seven term lists fetched"]
fn the_fetched_term_lists_compile_whole() {
    use crate::client::shelf::{Shelving, details, shelve};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = temp_dir("term-lists-whole");
    let fetched = [
        (Fetchable::NtiTerms, 17_995),
        (Fetchable::NtiNames, 9_000),
        (Fetchable::Huilin, 20_182),
        (Fetchable::FgsGlossary, 4_609),
        (Fetchable::CnotesClassical, 37_052),
        (Fetchable::Yupian, 22_809),
        (Fetchable::Guangyun, 25_336),
    ];
    let config = scratch.join("config.toml");
    let mut shelf = Vec::new();
    for (what, entries) in fetched {
        let (file, naming) = what.shelved_from(root).expect("a dictionary");
        let shelving = shelve(&file, naming, &mut shelf, &config, &scratch).expect("it compiles");
        let Shelving::Added(added) = shelving else {
            panic!("{what:?} was not added: {shelving:?}");
        };
        assert_eq!(Some(added.name.as_str()), naming.name, "{what:?}");
        assert_eq!(added.entries, entries, "{what:?}");
        assert_eq!(
            details(&added.row(None), &scratch)
                .and_then(|details| details.credit)
                .as_deref(),
            naming.credit,
            "{what:?}"
        );
    }
    let _ = fs::remove_dir_all(scratch);
}
