//! The list in `config.toml`, the files it names, and what loading it does
//! with a file that is not there.

use std::path::{Path, PathBuf};

use super::*;
use crate::client::fixtures::temp_dir;
use crate::client::settings::read;

mod loading;
mod staged;

const CEDICT_FIXTURE: &str = "tests/fixtures/cedict-small.u8";

/// A DSL dictionary of one word, written into `dir` as `name`.
fn dsl(dir: &Path, name: &str, title: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!("#NAME \"{title}\"\n銀行家\n\t[m1]banker[/m]\n"),
    )
    .expect("written");
    path
}

/// A `StarDict` set of one word, written into `dir` as `stem` and its
/// three extensions.
fn stardict(dir: &Path, stem: &str, title: &str) {
    let word = "銀行家";
    let entry = b"banker";
    let mut idx = word.as_bytes().to_vec();
    idx.push(0);
    idx.extend_from_slice(&0_u32.to_be_bytes());
    idx.extend_from_slice(&u32::try_from(entry.len()).expect("short").to_be_bytes());
    let ifo = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nwordcount=1\nidxfilesize={}\nbookname={title}\nsametypesequence=m\n",
        idx.len()
    );
    std::fs::write(dir.join(format!("{stem}.ifo")), ifo).expect("written");
    std::fs::write(dir.join(format!("{stem}.idx")), idx).expect("written");
    std::fs::write(dir.join(format!("{stem}.dict")), entry).expect("written");
}

fn cedict() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(CEDICT_FIXTURE)
}

/// What a fresh scratch directory imports into, and its settings file.
fn scratch(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = temp_dir(name);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let dictionaries = dir.join("dictionaries");
    (dir.clone(), dictionaries, dir.join("config.toml"))
}

#[test]
fn an_import_is_kept_compiled_and_listed_after_cedict() {
    let (dir, dictionaries, config) = scratch("shelf-import");
    let source = dsl(&dir, "bank.dsl", "銀行詞典");

    let added = import(
        std::slice::from_ref(&source),
        None,
        &Settings::default(),
        &config,
        &dictionaries,
    )
    .expect("it imports");
    std::fs::remove_file(&source).expect("the source can go");

    assert_eq!(added.name, "銀行詞典");
    assert_eq!(added.entries, 1);
    let (settings, unread) = read(&config);
    assert!(unread.is_empty(), "{unread:?}");
    assert_eq!(
        settings.dictionaries,
        [
            Shelved::cedict(true),
            Shelved {
                name: "銀行詞典".to_owned(),
                file: Some("銀行詞典.ldict".to_owned()),
                is_enabled: true,
                fetched: None,
            },
        ]
    );
    let (reader, left_out) = load_reader(
        Some(&cedict()),
        &settings.dictionaries,
        &dictionaries,
        Some(&dir),
    )
    .expect("it loads");
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(reader.look_up("銀行家", &[])[0].dictionary, "銀行詞典");
}

#[test]
fn two_fetched_in_one_run_are_both_listed() {
    let (dir, dictionaries, config) = scratch("shelf-two-fetched");
    let mut shelf = listed(Vec::new());
    for (file, title) in [("bank.dsl", "銀行詞典"), ("trade.dsl", "商業詞典")] {
        let source = dsl(&dir, file, title);
        let shelving = shelve(
            &source,
            Naming::default(),
            &mut shelf,
            &config,
            &dictionaries,
        )
        .expect("shelved");
        assert!(matches!(shelving, Shelving::Added(_)), "{shelving:?}");
    }
    let names: Vec<String> = read(&config)
        .0
        .dictionaries
        .into_iter()
        .map(|row| row.name)
        .collect();
    assert_eq!(names, [CEDICT, "銀行詞典", "商業詞典"]);
}

#[test]
fn a_dictionary_fetched_again_is_left_as_it_is() {
    let (dir, dictionaries, config) = scratch("shelf-fetched-again");
    let source = dsl(&dir, "bank.dsl", "銀行詞典");
    let mut shelf = listed(Vec::new());
    shelve(
        &source,
        Naming::default(),
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");
    let again = shelve(
        &source,
        Naming::default(),
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("not refused");
    assert!(
        matches!(&again, Shelving::Listed(name) if name == "銀行詞典"),
        "{again:?}"
    );
    assert_eq!(shelf.len(), 2);
    assert_eq!(files_in(&dictionaries), 1, "the second compile is not kept");
}

/// The ministry's 簡編本 of one word read `reading`, written into `dir` as
/// its release of `date` would be named.
fn concised(dir: &Path, date: &str, reading: &'static str) -> PathBuf {
    let path = dir.join(format!("dict_concised_2014_{date}.xlsx"));
    std::fs::write(&path, crate::dictionary::concised_workbook("八", reading)).expect("written");
    path
}

#[test]
fn a_fetch_names_a_dictionary_and_credits_it_where_its_file_does_not() {
    let (dir, dictionaries, config) = scratch("shelf-named-credited");
    let mut shelf = listed(Vec::new());
    let uncredited = dsl(&dir, "bank.dsl", "銀行詞典");
    let fallback = Some("a fetch's own credit");

    let shelving = shelve(
        &uncredited,
        Naming {
            fetch: "a-fetch",
            name: Some("銀行"),
            credit: fallback,
            layout: None,
        },
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");

    assert!(
        matches!(&shelving, Shelving::Added(added) if added.name == "銀行"),
        "{shelving:?}"
    );
    assert_eq!(
        details(&shelf[1], &dictionaries)
            .and_then(|details| details.credit)
            .as_deref(),
        Some("a fetch's own credit")
    );
    let credited = concised(&dir, "20260929", "bā");
    shelve(
        &credited,
        Naming {
            fetch: "a-fetch",
            name: None,
            credit: fallback,
            layout: None,
        },
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");
    let ministry = details(&shelf[2], &dictionaries)
        .and_then(|details| details.credit)
        .expect("credited");
    assert!(
        ministry.contains("20260929"),
        "the file's own credit stands: {ministry}"
    );
}

#[test]
fn a_new_release_fetched_takes_the_listed_ones_place() {
    let (dir, dictionaries, config) = scratch("shelf-new-release");
    let mut shelf = listed(Vec::new());
    let older = concised(&dir, "20250101", "bā");
    shelve(
        &older,
        Naming::default(),
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");
    let newer = concised(&dir, "20260929", "bá");

    let shelving = shelve(
        &newer,
        Naming::default(),
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("not refused");

    assert!(matches!(&shelving, Shelving::Replaced(_)), "{shelving:?}");
    assert_eq!(shelf.len(), 2, "the row is kept, not added again");
    assert_eq!(files_in(&dictionaries), 1);
    let kept = details(&shelf[1], &dictionaries)
        .and_then(|details| details.credit)
        .expect("credited");
    assert!(kept.contains("20260929"), "{kept}");
}

#[test]
fn a_dictionary_imported_by_hand_under_the_name_is_left_as_it_is() {
    let (dir, dictionaries, config) = scratch("shelf-hand-import-kept");
    let mut shelf = listed(Vec::new());
    // The reader's own copy, credited by its file as a fetched one would be.
    let by_hand = concised(&dir, "20250101", "bā");
    shelve(
        &by_hand,
        Naming::default(),
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");
    shelf[1].fetched = None;
    let before = std::fs::read(dictionaries.join(shelf[1].file.as_ref().expect("a file")));

    let fetched = concised(&dir, "20260929", "bá");
    let naming = Naming {
        fetch: "moe-concised",
        ..Naming::default()
    };
    let shelving =
        shelve(&fetched, naming, &mut shelf, &config, &dictionaries).expect("not refused");

    assert!(matches!(&shelving, Shelving::Listed(_)), "{shelving:?}");
    let after = std::fs::read(dictionaries.join(shelf[1].file.as_ref().expect("a file")));
    assert_eq!(before.ok(), after.ok(), "the reader's own is untouched");
}

#[test]
fn a_second_dictionary_of_the_same_name_is_refused() {
    let (dir, dictionaries, config) = scratch("shelf-twice");
    let source = dsl(&dir, "bank.dsl", "銀行詞典");
    import(
        std::slice::from_ref(&source),
        None,
        &Settings::default(),
        &config,
        &dictionaries,
    )
    .expect("it imports");
    let (settings, _) = read(&config);

    let error = import(
        std::slice::from_ref(&source),
        None,
        &settings,
        &config,
        &dictionaries,
    )
    .expect_err("the name is taken");
    assert!(error.contains("銀行詞典"), "{error}");
    let renamed =
        import(&[source], Some("另一本"), &settings, &config, &dictionaries).expect("renamed");
    assert_eq!(renamed.name, "另一本");
}

fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, Iterator::count)
}

#[test]
fn removing_a_dictionary_deletes_its_file_and_cedict_stays() {
    let (dir, dictionaries, config) = scratch("shelf-remove");
    let added = import(
        &[dsl(&dir, "bank.dsl", "銀行詞典")],
        None,
        &Settings::default(),
        &config,
        &dictionaries,
    )
    .expect("it imports");
    let (settings, _) = read(&config);

    let kept = remove(CEDICT, &settings.dictionaries, Some(&config), &dictionaries)
        .expect("nothing to do");
    assert_eq!(kept, settings.dictionaries);
    let kept = remove(
        "銀行詞典",
        &settings.dictionaries,
        Some(&config),
        &dictionaries,
    )
    .expect("it is removed");

    assert!(!added.path.exists());
    assert_eq!(kept, [Shelved::cedict(true)]);
    assert_eq!(read(&config).0.dictionaries, kept);
}

#[test]
fn a_file_name_keeps_every_script_and_steps_round_one_taken() {
    let dir = temp_dir("shelf-names");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    assert_eq!(
        free_name(&dir, "ABC Chinese-English (zh-en)"),
        "ABC-Chinese-English-zh-en.ldict"
    );
    assert_eq!(
        free_name(&dir, "教育部重編國語辭典(第五版)"),
        "教育部重編國語辭典-第五版.ldict"
    );
    assert_eq!(free_name(&dir, "///"), "dictionary.ldict");
    std::fs::write(dir.join("dictionary.ldict"), b"").expect("written");
    assert_eq!(free_name(&dir, "///"), "dictionary-2.ldict");
}

#[test]
fn a_list_with_no_cedict_row_has_it_first() {
    let added = Shelved {
        name: "ABC".to_owned(),
        file: Some("abc.ldict".to_owned()),
        is_enabled: false,
        fetched: None,
    };
    assert_eq!(listed(vec![added.clone()]), [Shelved::cedict(true), added]);
}

/// A dictionary is named on the card by its row, so a name changed in the
/// file is the name the list and the card agree on.
#[test]
fn a_dictionary_is_named_by_its_row() {
    let (dir, dictionaries, config) = scratch("shelf-renamed");
    import(
        &[dsl(&dir, "bank.dsl", "銀行詞典")],
        None,
        &Settings::default(),
        &config,
        &dictionaries,
    )
    .expect("it imports");
    let (mut settings, _) = read(&config);
    "改名".clone_into(&mut settings.dictionaries[1].name);
    let (reader, _) = load_reader(
        Some(&cedict()),
        &settings.dictionaries,
        &dictionaries,
        Some(&dir),
    )
    .expect("it loads");
    assert_eq!(reader.look_up("銀行家", &[])[0].dictionary, "改名");
}

/// A file published as delimited text is read by the layout its fetch
/// names, which its name could not say: NTI's `.txt` is no CC-CEDICT.
#[test]
fn a_fetched_term_list_is_read_by_its_layout() {
    let (dir, dictionaries, config) = scratch("shelf-term-list");
    let mut shelf = listed(Vec::new());
    let file = dir.join("buddhist_terminology.txt");
    std::fs::write(
        &file,
        include_bytes!("../../../tests/fixtures/terms/nti.tsv"),
    )
    .expect("the fixture");

    let shelving = shelve(
        &file,
        Naming {
            fetch: "nti-terms",
            name: Some("NTI 佛教術語"),
            credit: Some("佛光山; CC BY-SA 3.0"),
            layout: Some(Layout::Nti),
        },
        &mut shelf,
        &config,
        &dictionaries,
    )
    .expect("shelved");

    let Shelving::Added(added) = shelving else {
        panic!("not added: {shelving:?}");
    };
    assert_eq!(added.name, "NTI 佛教術語");
    assert_eq!(added.entries, 3, "般若, 菩提 and 七寶");
    assert_eq!(
        details(&shelf[1], &dictionaries)
            .and_then(|details| details.credit)
            .as_deref(),
        Some("佛光山; CC BY-SA 3.0")
    );
}
