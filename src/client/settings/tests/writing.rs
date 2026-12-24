//! The file written back whole or not at all, so a write cut short never
//! leaves the reader's settings half written.

use super::HAND_WRITTEN;
use crate::client::fixtures::temp_dir;
use crate::client::settings::{Setting, write};

/// A write that cannot finish is an error, and the file the reader wrote is
/// as they left it, byte for byte.
#[test]
fn a_write_that_fails_leaves_the_file_as_it_was() {
    let dir = temp_dir("settings-unwritten");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(dir.join("config.partial")).expect("something in the way");
    std::fs::write(&path, HAND_WRITTEN).expect("a file");

    assert!(write(&path, &Setting::Cpu(false)).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("still there"),
        HAND_WRITTEN
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// What the file is written as on its way leaves nothing behind.
#[test]
fn a_write_leaves_nothing_beside_the_file() {
    let dir = temp_dir("settings-alone");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(&path, HAND_WRITTEN).expect("a file");

    write(&path, &Setting::Cpu(false)).expect("written");

    let held: Vec<_> = std::fs::read_dir(&dir)
        .expect("the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(held, ["config.toml"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// A `config.toml` that is a link, as a checkout of dotfiles makes it,
/// stays one: what is written goes to the file it points at.
#[cfg(unix)]
#[test]
fn a_linked_file_stays_a_link() {
    use crate::client::settings::read;

    let dir = temp_dir("settings-linked");
    let target = dir.join("dotfiles").join("config.toml");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(dir.join("dotfiles")).expect("a directory");
    std::fs::write(&target, HAND_WRITTEN).expect("a file");
    std::os::unix::fs::symlink(&target, &path).expect("a link");

    write(&path, &Setting::Cpu(false)).expect("written");

    let link = std::fs::symlink_metadata(&path).expect("the link");
    assert!(link.file_type().is_symlink(), "the link became a file");
    assert!(!read(&target).0.cpu, "the file linked to was not written");
    let _ = std::fs::remove_dir_all(dir);
}

/// The file keeps the permissions the reader gave it: a private one stays
/// private, and one made read-only is refused and left as it was.
#[cfg(unix)]
#[test]
fn a_files_mode_is_kept_and_a_locked_one_refused() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("settings-mode");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(&path, HAND_WRITTEN).expect("a file");
    let mode_of = || {
        std::fs::metadata(&path)
            .expect("the file")
            .permissions()
            .mode()
            & 0o777
    };

    std::fs::set_permissions(&path, Permissions::from_mode(0o600)).expect("made private");
    write(&path, &Setting::Cpu(false)).expect("written");
    assert_eq!(mode_of(), 0o600);

    std::fs::set_permissions(&path, Permissions::from_mode(0o444)).expect("made read-only");
    let locked = std::fs::read_to_string(&path).expect("the file");
    assert!(write(&path, &Setting::Cpu(true)).is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("still there"), locked);
    assert_eq!(mode_of(), 0o444);
    let _ = std::fs::remove_dir_all(dir);
}

/// A `.partial` a write cut short left behind, which someone else may hold
/// open, is not what the next write fills: they read nothing of it.
#[cfg(unix)]
#[test]
fn a_partial_held_open_is_not_written_into() {
    use std::io::Read;

    let dir = temp_dir("settings-held");
    let path = dir.join("config.toml");
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(&path, HAND_WRITTEN).expect("a file");
    std::fs::write(dir.join("config.partial"), "").expect("a leftover");
    let mut held = std::fs::File::open(dir.join("config.partial")).expect("held open");

    write(&path, &Setting::Cpu(false)).expect("written");

    let mut seen = String::new();
    held.read_to_string(&mut seen).expect("read");
    assert_eq!(seen, "");
    let _ = std::fs::remove_dir_all(dir);
}
