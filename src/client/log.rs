//! What a session writes down about itself.
//!
//! A reader runs inside an alternate screen, so nothing it might print is
//! anywhere a person can read it, and the panic hook keeps the graphics
//! driver's own complaint off the screen deliberately — it is raised once
//! per failed allocation and would otherwise be printed over the page.
//! Kept back and recorded nowhere, it left a device failure with nothing to
//! read afterwards, which is what this is for.
//!
//! One file per session, truncated as it opens: what it holds is the run
//! that has just gone wrong, which is what a report wants, and nothing
//! grows without bound. It is written unbuffered, since what it exists to
//! hold is the last thing a session did before it stopped.
//!
//! wgpu, cubecl and burn emit `log` records where the framework emits
//! `tracing` ones, and one file wants both, so the bridge between them is
//! installed here beside the subscriber that writes it.
//!
//! Wired here rather than through the framework's own logging plugin,
//! which would do the same three steps: this runs in `main` before the
//! terminal is taken, where a plugin builds inside the app - and a session
//! whose dictionary will not load never builds one.

use std::fs::File;
use std::io;
use std::path::Path;

use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;

/// What the file is called, under a directory of our own.
const LOG_FILE: &str = "langdu.log";

/// What a record of our own is targeted at.
///
/// A target is the module path, rooted at the crate a record was written
/// in, and a filter matches it as a prefix: ours is `langdu`, so one name
/// covers the binary and every module.
const OURS: &str = "langdu";

/// What a session's own account of itself is written at.
const OURS_AT: Level = Level::INFO;

/// What the dependencies are written at.
///
/// Their info is a stream — every shader compiled, every buffer taken —
/// where what is wanted from them is the sentence before a failure.
const THEIRS_AT: Level = Level::WARN;

/// What is written and what is not: our own account of the session, and
/// from everything else only what went wrong.
fn filter() -> Targets {
    Targets::new()
        .with_default(THEIRS_AT)
        .with_target(OURS, OURS_AT)
}

/// Starts writing this session to `dir`, which is created if it is not
/// there.
///
/// # Errors
///
/// The directory could not be made, the file not opened for writing, or
/// either global install refused, something having installed one already.
pub fn open(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = File::create(dir.join(LOG_FILE))?;

    // Before the subscriber, so a session told it has no log has none.
    tracing_log::LogTracer::init().map_err(refused)?;

    let written = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(file);
    // Not `try_init`, which installs the bridge a second time wherever a
    // dependency turns on `tracing-subscriber`'s `tracing-log`.
    let subscriber = tracing_subscriber::registry().with(written.with_filter(filter()));
    tracing::subscriber::set_global_default(subscriber).map_err(refused)?;
    tracing::info!("the session began");
    Ok(())
}

/// What a global install that was refused reads as.
fn refused(why: impl std::fmt::Display) -> io::Error {
    io::Error::other(why.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;

    use tracing_subscriber::Layer;
    use tracing_subscriber::layer::SubscriberExt;

    use super::{OURS, open};
    use crate::client::fixtures::temp_dir;

    /// A writer a test can read back, standing in for the file.
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl tracing_subscriber::fmt::MakeWriter<'_> for Kept {
        type Writer = Self;

        fn make_writer(&self) -> Self::Writer {
            self.clone()
        }
    }

    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("the buffer").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What the filter lets through, which is the whole of what makes the
    /// file readable: our own account of the session, and from everything
    /// else only what went wrong.
    #[test]
    fn ours_is_kept_and_a_dependency_only_when_it_complains() {
        let kept = Kept::default();
        let layer = tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(kept.clone())
            .with_filter(super::filter());
        let subscriber = tracing_subscriber::registry().with(layer);

        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: OURS, "a pass ran");
            tracing::info!(target: "wgpu_core::device", "a buffer was taken");
            tracing::warn!(target: "wgpu_core::device", "Out of Memory");
        });

        let written = String::from_utf8(kept.0.lock().expect("the buffer").clone()).expect("utf-8");
        assert!(written.contains("a pass ran"), "{written}");
        assert!(!written.contains("a buffer was taken"), "{written}");
        assert!(written.contains("Out of Memory"), "{written}");
        assert!(
            !written.contains('\u{1b}'),
            "a file is not a terminal: {written}"
        );
    }

    /// A session with nowhere to write is one that says so and reads on,
    /// which is what the caller is left to decide by an error.
    #[test]
    fn a_directory_that_cannot_be_made_is_an_error() {
        let dir = temp_dir("log");
        std::fs::write(&dir, b"not a directory").expect("the file");

        assert!(open(&dir.join("under")).is_err());

        std::fs::remove_file(&dir).expect("the file");
    }

    /// The one test in this binary to install the globals, each once: a
    /// second install of the bridge had every session say it had no log.
    #[test]
    fn a_session_log_opens() {
        let dir = temp_dir("log-opens");

        open(&dir).expect("the log opens");
        tracing::info!(target: OURS, "written");

        let written = std::fs::read_to_string(dir.join(super::LOG_FILE)).expect("the file");
        assert!(written.contains("written"), "{written}");
        let first = written.lines().next().unwrap_or_default();
        assert!(first.contains("the session began"), "{written}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A filter names a target, and a target is a module path rooted at
    /// the crate it was written in - which is what silently dropped every
    /// line of our own when the name here did not prefix it.
    #[test]
    fn our_target_is_what_a_record_here_is_written_under() {
        let root = module_path!().split("::").next().expect("a crate");
        assert!(root.starts_with(OURS), "{root} is not under {OURS}");
    }
}
