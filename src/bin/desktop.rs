//! The reader in a window, for where no terminal starts it: a desktop entry,
//! a shortcut, an app bundle. It runs the `langdu` installed beside it as
//! `langdu desktop`, with its own arguments, so the library is linked once.
#![windows_subsystem = "windows"]
#![expect(
    clippy::print_stderr,
    reason = "the launcher says why it could not start where it was started"
)]

use std::env;
use std::io;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let langdu = match env::current_exe() {
        Ok(me) => me.with_file_name(format!("langdu{}", env::consts::EXE_SUFFIX)),
        Err(error) => {
            eprintln!("langdu-desktop: cannot tell where it is installed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut command = Command::new(&langdu);
    command.arg("desktop").args(env::args_os().skip(1));
    let error = handed_over(&mut command);
    eprintln!("langdu-desktop: cannot start {}: {error}", langdu.display());
    ExitCode::FAILURE
}

/// Becomes `langdu`, so the desktop sees one process; returns only if it
/// could not.
#[cfg(unix)]
fn handed_over(command: &mut Command) -> io::Error {
    use std::os::unix::process::CommandExt;
    command.exec()
}

/// Runs `langdu` without the console a console program would open, and exits
/// with its code; returns only if it could not start.
#[cfg(windows)]
fn handed_over(command: &mut Command) -> io::Error {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match command.creation_flags(CREATE_NO_WINDOW).status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => error,
    }
}
