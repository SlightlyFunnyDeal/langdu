//! The news sources the file lists, read and written back.

use super::{HAND_WRITTEN, its_unknown_key};
use crate::client::fixtures::temp_dir;
use crate::client::news::{Feed, default_feeds};
use crate::client::settings::file::parse;
use crate::client::settings::{Unread, read, write_feeds};

fn feed(name: &str, url: &str) -> Feed {
    Feed {
        name: name.to_owned(),
        url: url.to_owned(),
    }
}

/// A feed is a name and a page's address; a row missing either, or naming
/// something that is not a page, is said by its place and left out.
#[test]
fn the_feeds_are_read_and_a_bad_row_is_said() {
    let (settings, unread) = parse(
        "[[feeds]]\nname = \"甲\"\nurl = \"https://a.example/rss\"\n\
         [[feeds]]\nname = \"乙\"\n\
         [[feeds]]\nname = \"丙\"\nurl = \"ftp://c.example/rss\"\n\
         [[feeds]]\nname = \"丁\"\nurl = \"http://d.example/atom\"\n",
    );

    assert_eq!(
        settings.feeds,
        [
            feed("甲", "https://a.example/rss"),
            feed("丁", "http://d.example/atom")
        ]
    );
    let keys: Vec<&str> = unread
        .iter()
        .map(|why| match why {
            Unread::Value { key, .. } => key.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(keys, ["feeds[1]", "feeds[2]"]);
}

/// No list is the defaults; a list emptied on purpose stays empty, which
/// is why an empty one is written as one rather than as nothing.
#[test]
fn no_feeds_are_the_defaults_and_an_emptied_list_stays_empty() {
    assert_eq!(parse("").0.feeds, default_feeds());
    assert_ne!(default_feeds(), []);

    let dir = temp_dir("settings-feeds-empty");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("config.toml");
    write_feeds(&path, &[]).expect("it writes");

    let (settings, unread) = read(&path);
    assert!(unread.is_empty(), "{unread:?}");
    assert_eq!(settings.feeds, []);
}

/// The feeds are written over whole, beside what the reader wrote.
#[test]
fn the_feeds_are_written_back_beside_what_the_reader_wrote() {
    let dir = temp_dir("settings-feeds");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("config.toml");
    std::fs::write(&path, HAND_WRITTEN).expect("written");
    let feeds = [feed("報導者", "https://www.twreporter.org/a/rss2.xml")];

    write_feeds(&path, &feeds).expect("it writes");

    let text = std::fs::read_to_string(&path).expect("read back");
    assert!(text.starts_with("# my settings"), "{text}");
    let (settings, unread) = read(&path);
    assert_eq!(unread, [its_unknown_key()]);
    assert_eq!(settings.feeds, feeds);
    assert_eq!(settings.dictionaries.len(), 2);
}
