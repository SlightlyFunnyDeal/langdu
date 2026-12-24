//! A dictionary staged beside the kept ones, until it is kept or let go of.

use super::*;

/// The picker chooses one file, so any part of a `StarDict` set brings the
/// rest of it, and nothing else beside it.
#[test]
fn one_part_of_a_stardict_set_compiles_the_whole_of_it() {
    let (dir, dictionaries, _) = scratch("shelf-stardict");
    stardict(&dir, "bank", "銀行詞典");
    stardict(&dir, "other", "別的");

    for part in ["bank.idx", "bank.ifo", "bank.dict"] {
        let staged = stage(&[dir.join(part)], None, None, &dictionaries).expect("it compiles");
        assert_eq!(staged.name(), "銀行詞典", "from {part}");
    }
}

/// Keeping checks the list as it is handed; one refused, or let go of
/// unkept, leaves no file behind.
#[test]
fn a_staged_dictionary_not_kept_leaves_nothing() {
    let (dir, dictionaries, _) = scratch("shelf-keep");
    let source = dsl(&dir, "bank.dsl", "銀行詞典");
    let listed = [Shelved {
        name: "銀行詞典".to_owned(),
        file: Some("elsewhere.ldict".to_owned()),
        is_enabled: false,
        fetched: None,
    }];

    let staged = stage(std::slice::from_ref(&source), None, None, &dictionaries).expect("staged");
    assert_eq!(files_in(&dictionaries), 1);
    let error = keep(staged, &listed).expect_err("the name is taken");
    assert!(error.contains("銀行詞典"), "{error}");
    assert_eq!(files_in(&dictionaries), 0, "a refusal kept its file");

    drop(stage(std::slice::from_ref(&source), None, None, &dictionaries).expect("staged"));
    assert_eq!(files_in(&dictionaries), 0, "letting go kept its file");

    let staged = stage(&[source], None, None, &dictionaries).expect("staged");
    let added = keep(staged, &[]).expect("it is kept");
    assert!(added.path.exists());
    assert_eq!(added.row(None).file.as_deref(), Some("銀行詞典.ldict"));
    assert_eq!(files_in(&dictionaries), 1);
}

/// An import and a fetch may each be staging one: neither is written over
/// the other, nor takes the other's file with it as it goes.
#[test]
fn two_dictionaries_staged_at_once_are_two_files() {
    let (dir, dictionaries, _) = scratch("shelf-two-staged");
    let staged = |file: &str, name: &str| {
        let source = dsl(&dir, file, name);
        stage(&[source], None, None, &dictionaries).expect("staged")
    };

    let bank = staged("bank.dsl", "銀行詞典");
    let court = staged("court.dsl", "法律詞典");

    assert_eq!(files_in(&dictionaries), 2);
    drop(bank);
    let kept = keep(court, &[]).expect("its file is there");
    assert_eq!(kept.name, "法律詞典");
}

/// What a process that ended part way staged goes as the next is staged.
/// One still held stays, and so does an empty one, whose owner may be about
/// to lock it, and a kept one.
#[test]
fn a_staged_file_left_behind_goes_as_the_next_is_staged() {
    let (dir, dictionaries, _) = scratch("shelf-left-behind");
    let source = dsl(&dir, "bank.dsl", "銀行詞典");
    let staged = || stage(std::slice::from_ref(&source), None, None, &dictionaries);
    let live = staged().expect("staged");
    let left = |name: &str, bytes: &str| {
        let at = dictionaries.join(name);
        std::fs::write(&at, bytes).expect("written");
        at
    };
    let dead = left(".importing-1-0.ldict", "cut sh");
    let empty = left(".importing-1-1.ldict", "");
    let kept = left("銀行.ldict", "kept");

    let next = staged().expect("staged");

    assert!(!dead.exists(), "what was left behind stayed");
    assert!(empty.exists() && kept.exists(), "another's was removed");
    keep(live, &[]).expect("its file is there");
    drop(next);
}
