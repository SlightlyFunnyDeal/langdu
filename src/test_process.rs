//! A test run in a process of its own, for what changes something one per
//! process: the catalogue's locale, which every other test reads Chinese
//! frames in.

use std::process::Command;

/// What tells the process it is the one the test runs in.
const ISOLATED: &str = "LANGDU_TEST_ISOLATED";

/// What that process prints once the test's body has returned.
const PASSED: &str = "the body of the isolated test returned";

/// Runs `body` in a process of its own: this test binary again, asked for
/// `test` alone, which then runs `body` where it is the only test running.
/// An ignored test is run there too, so one asked for with `--ignored`
/// gets a process of its own.
///
/// # Panics
///
/// Where `body` does, in either process; or no test is called `test`; or the
/// process does not exit cleanly.
pub fn in_own_process(test: &str, body: impl FnOnce()) {
    if std::env::var_os(ISOLATED).is_some() {
        body();
        println!("{PASSED}");
        // Past libc's exit handlers, as `main` leaves: the NVIDIA driver can
        // crash or hang in them.
        #[cfg(unix)]
        signal_hook::low_level::exit(0);
        #[cfg(not(unix))]
        return;
    }
    let binary = std::env::current_exe().expect("the test binary");
    let output = Command::new(binary)
        .args([
            test,
            "--exact",
            "--include-ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ISOLATED, "1")
        .output()
        .expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains(PASSED),
        "{test} failed in its own process ({}):\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(test)]
mod tests {
    use super::in_own_process;

    /// A test binary asked for a test it does not have exits cleanly, having
    /// run nothing.
    #[test]
    #[should_panic(expected = "failed in its own process")]
    fn a_test_that_did_not_run_is_a_failure() {
        in_own_process("test_process::tests::there_is_no_such_test", || {});
    }

    /// The process is this test again, whose panic is expected there too, so
    /// it exits cleanly without its body having returned.
    #[test]
    #[should_panic(expected = "failed in its own process")]
    fn a_body_that_panics_is_a_failure() {
        in_own_process(
            "test_process::tests::a_body_that_panics_is_a_failure",
            || panic!("the body failed in its own process"),
        );
    }
}
