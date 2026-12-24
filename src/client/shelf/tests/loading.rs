//! The shelf read into a reader: what loads, in what order, and what is
//! left out and said.

use super::*;
use crate::dictionary::{Body, Builder, RunKind};

/// A compiled dictionary holding 你好, which CC-CEDICT holds too, written
/// into `dir` as `file`.
fn hello(dir: &Path, file: &str) {
    let mut builder = Builder::new("問候");
    let mut body = Body::new();
    body.push(RunKind::Plain, "hello");
    builder.push(["你好"], None, body).expect("it fits");
    let dictionary = builder.finish().expect("it holds entries").dictionary;
    std::fs::create_dir_all(dir).expect("a directory");
    std::fs::write(dir.join(file), dictionary.compiled()).expect("written");
}

/// Where the CC-CEDICT built in is kept compiled in `cache`.
fn kept_cedict(cache: &Path) -> PathBuf {
    let date = crate::dictionary::built_in_cedict_date().expect("the snapshot is dated");
    cache.join("cedict").join(format!("{date}.ldict"))
}

fn row(name: &str, file: &str) -> Shelved {
    Shelved {
        name: name.to_owned(),
        file: Some(file.to_owned()),
        is_enabled: true,
        fetched: None,
    }
}

#[test]
fn cedict_goes_first_where_the_shelf_does_not_list_it() {
    let dir = temp_dir("shelf-unlisted");
    hello(&dir, "hello.ldict");
    let (reader, left_out) = load_reader(
        Some(&cedict()),
        &[row("問候", "hello.ldict")],
        &dir,
        Some(&dir),
    )
    .expect("it loads");
    assert!(left_out.is_empty(), "{left_out:?}");
    let found = reader.look_up("你好", &[]);
    let names: Vec<&str> = found.iter().map(|found| found.dictionary).collect();
    assert_eq!(names, [CEDICT, "問候"]);
}

#[test]
fn a_listed_file_that_is_gone_is_left_out_and_said() {
    let shelf = [Shelved::cedict(true), row("不見了", "gone.ldict")];
    let dir = temp_dir("shelf-gone");
    let (reader, left_out) =
        load_reader(Some(&cedict()), &shelf, &dir, Some(&dir)).expect("CC-CEDICT still loads");
    assert_eq!(left_out.len(), 1);
    assert!(left_out[0].contains("不見了"), "{left_out:?}");
    assert!(!reader.look_up("你好", &[]).is_empty());
}

/// A disabled dictionary is not read, so a file of its that is gone is
/// nothing to say, and it reaches no card.
#[test]
fn a_disabled_dictionary_is_not_read_at_all() {
    let shelf = [
        Shelved::cedict(true),
        Shelved {
            is_enabled: false,
            ..row("停用", "gone.ldict")
        },
    ];
    let dir = temp_dir("shelf-disabled");
    let (_, left_out) = load_reader(Some(&cedict()), &shelf, &dir, Some(&dir)).expect("it loads");
    assert!(left_out.is_empty(), "{left_out:?}");
}

/// Where no file is named, the words are looked up in the CC-CEDICT built in,
/// kept compiled in the cache, and read from there after.
#[test]
fn no_file_named_reads_the_dictionary_built_in_and_keeps_it_compiled() {
    let cache = temp_dir("shelf-built-in");
    let (reader, left_out) = load_reader(None, &[Shelved::cedict(true)], &cache, Some(&cache))
        .expect("the built-in loads");
    assert!(left_out.is_empty(), "{left_out:?}");
    let found = reader.look_up("圖書館", &[]);
    assert_eq!(found.first().map(|found| found.dictionary), Some(CEDICT));

    let kept = kept_cedict(&cache);
    let folder = kept.parent().expect("a folder");
    hello(folder, &kept.file_name().expect("a name").to_string_lossy());
    let (reader, _) = load_reader(None, &[Shelved::cedict(true)], &cache, Some(&cache))
        .expect("the kept one loads");
    assert!(
        reader.look_up("圖書館", &[]).is_empty(),
        "the snapshot was parsed again"
    );
    assert_eq!(reader.look_up("你好", &[])[0].dictionary, "問候");
}

#[test]
fn a_kept_cedict_that_will_not_read_is_made_again_and_an_earlier_one_goes() {
    let cache = temp_dir("shelf-remade");
    let kept = kept_cedict(&cache);
    std::fs::create_dir_all(kept.parent().expect("a folder")).expect("a directory");
    let earlier = kept.with_file_name("2000-01-01.ldict");
    std::fs::write(&kept, b"not a dictionary").expect("written");
    std::fs::write(&earlier, b"an earlier snapshot's").expect("written");
    let (reader, _) = load_reader(None, &[Shelved::cedict(true)], &cache, Some(&cache))
        .expect("the built-in loads");
    assert!(!reader.look_up("圖書館", &[]).is_empty());
    let remade = std::fs::read(&kept).expect("kept");
    assert!(
        Dictionary::from_compiled(remade).is_ok(),
        "it was not made again"
    );
    assert!(!earlier.exists(), "the earlier snapshot's is still there");
}

#[test]
fn what_is_left_out_is_said_in_shelf_order() {
    let shelf = [
        row("甲", "a.ldict"),
        Shelved::cedict(true),
        row("乙", "b.ldict"),
        row("丙", "c.ldict"),
    ];
    let dir = temp_dir("shelf-order");
    let (_, left_out) = load_reader(Some(&cedict()), &shelf, &dir, Some(&dir)).expect("it loads");
    let said: Vec<bool> = ["甲", "乙", "丙"]
        .iter()
        .zip(&left_out)
        .map(|(name, notice)| notice.contains(name))
        .collect();
    assert_eq!(said, [true, true, true], "{left_out:?}");
}

#[test]
fn a_cedict_that_will_not_read_fails_the_start_with_its_error() {
    let dir = temp_dir("shelf-no-cedict");
    let gone = dir.join("cedict.u8");
    let error = load_reader(Some(&gone), &[Shelved::cedict(true)], &dir, Some(&dir))
        .expect_err("there is no reader without CC-CEDICT");
    assert!(error.contains("cedict.u8"), "{error}");
}

#[test]
fn a_second_cedict_row_is_not_read() {
    let dir = temp_dir("shelf-two-cedicts");
    let shelf = [Shelved::cedict(true), Shelved::cedict(false)];
    let (reader, _) = load_reader(Some(&cedict()), &shelf, &dir, Some(&dir)).expect("it loads");
    let found = reader.look_up("你好", &[]);
    let names: Vec<&str> = found.iter().map(|found| found.dictionary).collect();
    assert_eq!(names, [CEDICT]);
}

/// `--no-cache` writes nothing: the CC-CEDICT built in is parsed and kept
/// nowhere.
#[test]
fn with_no_cache_the_built_in_is_kept_nowhere() {
    let dir = temp_dir("shelf-no-cache");
    std::fs::create_dir_all(&dir).expect("a directory");
    let (reader, _) =
        load_reader(None, &[Shelved::cedict(true)], &dir, None).expect("the built-in loads");
    assert!(!reader.look_up("圖書館", &[]).is_empty());
    let written = std::fs::read_dir(&dir).expect("listed").count();
    assert_eq!(written, 0, "something was written beside the dictionaries");
}
