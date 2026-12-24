//! The `langdu` command.

use std::process::ExitCode;

fn main() -> ExitCode {
    let code = langdu::run();
    #[cfg(unix)]
    leave(code);
    #[cfg(not(unix))]
    code
}

/// Ends the process without libc's exit handlers, with 0 for a success and 1
/// for anything else.
///
/// The NVIDIA driver goes on compiling shaders on threads of its own after
/// Qwen3 has spoken, and a process that runs the exit handlers under them can
/// crash or never end. Waiting for the device does not help: its queue is
/// already empty by then.
#[cfg(unix)]
fn leave(code: ExitCode) -> ! {
    use std::io::Write;

    // `_exit` skips std's flush too; like std's, this one ignores a failure.
    let _ = std::io::stdout().flush();
    signal_hook::low_level::exit(i32::from(code != ExitCode::SUCCESS))
}
