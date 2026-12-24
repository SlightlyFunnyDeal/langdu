//! Dictionaries read from the archives they are published in.

use std::io::{Cursor, Write};

use crate::dictionary::Dictionary;
use crate::dictionary::error::Error;
use crate::dictionary::import::Named;

/// A one-entry `StarDict` set under `folder`: its `.ifo`, `.idx` and `.dict`.
fn set(folder: &str) -> Vec<(String, Vec<u8>)> {
    let entry = "正定。";
    let mut idx = "三昧".as_bytes().to_vec();
    idx.push(0);
    idx.extend_from_slice(&0_u32.to_be_bytes());
    idx.extend_from_slice(&u32::try_from(entry.len()).expect("short").to_be_bytes());
    let ifo = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nwordcount=1\nidxfilesize={}\n\
         bookname=佛學小辭典\nsametypesequence=m\nauthor=DILA\n",
        idx.len()
    );
    vec![
        (format!("{folder}/small.ifo"), ifo.into_bytes()),
        (format!("{folder}/small.idx"), idx),
        (format!("{folder}/small.dict"), entry.as_bytes().to_vec()),
    ]
}

fn zipped(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .expect("a file starts");
        zip.write_all(bytes).expect("it is written");
    }
    zip.finish().expect("the zip closes").into_inner()
}

fn imported(name: &str, bytes: &[u8]) -> Result<Dictionary, Error> {
    Dictionary::import(&[Named { name, bytes }], None).map(|imported| imported.dictionary)
}

/// A zipped set reads in place, what a Mac packs beside it passed over, even
/// a resource fork that ends `.ifo`.
#[test]
fn a_zipped_stardict_reads_without_what_a_mac_adds() {
    let mut files = set("stardict-small.dila");
    files.push((
        "__MACOSX/stardict-small.dila/._small.ifo".to_owned(),
        b"fork".to_vec(),
    ));
    files.push((
        "stardict-small.dila/._small.idx".to_owned(),
        b"fork".to_vec(),
    ));

    let dictionary = imported("stardict-small.dila.zip", &zipped(&files)).expect("it reads");

    assert_eq!(dictionary.name(), "佛學小辭典");
    assert_eq!(dictionary.look_up("三昧").len(), 1);
    assert_eq!(dictionary.credit.as_deref(), Some("DILA"));
}

/// A bzip2'd tar reads the same way.
#[test]
fn a_tarred_stardict_reads_in_place() {
    let mut tarred = tar::Builder::new(bzip2::write::BzEncoder::new(
        Vec::new(),
        bzip2::Compression::default(),
    ));
    for (name, bytes) in set("stardict-small") {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tarred
            .append_data(&mut header, name, bytes.as_slice())
            .expect("an entry");
    }
    let archive = tarred
        .into_inner()
        .expect("the tar")
        .finish()
        .expect("the bzip2");

    let dictionary = imported("stardict-small.tar.bz2", &archive).expect("it reads");

    assert_eq!(dictionary.look_up("三昧").len(), 1);
}

/// An archive of no set, or of two, says how many it found.
#[test]
fn an_archive_of_no_set_or_two_is_refused() {
    let mut two = set("one");
    two.extend(set("two"));
    for (files, count) in [
        (vec![("readme.txt".to_owned(), b"hi".to_vec())], "0"),
        (two, "2"),
    ] {
        let Err(Error::Unsupported(reason)) = imported("pack.zip", &zipped(&files)) else {
            panic!("not refused as unsupported");
        };
        assert!(reason.contains(&format!("holds {count}")), "{reason}");
    }
}
