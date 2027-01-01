//! What the terminal draws a picture from, asked once, before the keys are
//! read: the answer comes back on the same input they do.

use std::env;
use std::process::{Command, Stdio};

use plurimus::ratatui_crossterm::crossterm::terminal::{
    WindowSize, disable_raw_mode, enable_raw_mode, window_size,
};
use ratatui_image::FontSize;
use ratatui_image::picker::{Picker, ProtocolType};

/// What tmux says of the terminal it is drawn in, and the most bytes it takes
/// in one sequence.
const TMUX_SAYS: &str = "#{client_termfeatures} #{input-buffer-size}";

/// What tmux takes in one sequence where it has no setting for it.
const TMUX_TAKES: usize = 1 << 20;

/// How a terminal that draws pictures is given them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// What they are encoded as.
    pub protocol: ProtocolType,
    /// The most bytes one may come to, where a longer one is dropped unsaid.
    pub most: Option<usize>,
}

/// How this terminal is given pictures, and the size of its cells in pixels;
/// nothing where it draws none, or says too little to fit one to its cells.
pub fn asked() -> Option<(Format, FontSize)> {
    let (format, said) = if is_in_tmux() {
        (through_tmux(&tmux_says()?)?, None)
    } else {
        let picker = picked()?;
        let format = Format {
            protocol: picker.protocol_type(),
            most: None,
        };
        (format, Some(picker.font_size()))
    };
    let is_drawn = format.protocol != ProtocolType::Halfblocks;
    let cell = cell_now().or(said)?;
    tracing::info!(?format, ?cell, "asked the terminal how it draws pictures");
    is_drawn.then_some((format, cell))
}

/// The size of a cell in pixels as the terminal's window now has it, if it
/// says.
pub fn cell_now() -> Option<FontSize> {
    cell_in(&window_size().ok()?)
}

fn cell_in(window: &WindowSize) -> Option<FontSize> {
    let width = window.width.checked_div(window.columns)?;
    let height = window.height.checked_div(window.rows)?;
    (width > 0 && height > 0).then(|| FontSize::new(width, height))
}

/// Whether tmux draws this terminal. It is looked for as the picker does, and
/// further: one built inside tmux turns on `allow-passthrough` for the pane,
/// which is the reader's to decide.
fn is_in_tmux() -> bool {
    let is_tmuxs = |name: &str, says: &str| env::var(name).is_ok_and(|is| is.starts_with(says));
    env::var_os("TMUX").is_some() || is_tmuxs("TERM", "tmux") || is_tmuxs("TERM_PROGRAM", "tmux")
}

fn tmux_says() -> Option<String> {
    let said = Command::new("tmux")
        .args(["display-message", "-p", TMUX_SAYS])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(said.stdout).ok()
}

/// How tmux is given pictures, by what it `said` to [`TMUX_SAYS`]. Asked as a
/// terminal it always answers that it draws sixel, and where the one it is
/// drawn in does not, it writes a box in the picture's place.
fn through_tmux(said: &str) -> Option<Format> {
    let (features, takes) = said.trim_end_matches('\n').split_once(' ')?;
    features
        .split(',')
        .any(|feature| feature == "sixel")
        .then(|| Format {
            protocol: ProtocolType::Sixel,
            most: Some(takes.parse().unwrap_or(TMUX_TAKES)),
        })
}

/// What the terminal answers. Raw mode is turned on around the asking, since
/// what it was before is then put back even where the picker, unanswered,
/// leaves the terminal as it had it.
fn picked() -> Option<Picker> {
    enable_raw_mode().ok()?;
    let picker = Picker::from_query_stdio();
    disable_raw_mode().ok()?;
    picker
        .inspect_err(|why| tracing::info!(%why, "the terminal did not say how it draws pictures"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::{TMUX_TAKES, cell_in, through_tmux};
    use plurimus::ratatui_crossterm::crossterm::terminal::WindowSize;
    use ratatui_image::picker::ProtocolType;

    /// Only the features of the terminal tmux is drawn in say whether a
    /// picture is, and a tmux with no setting for it takes a mebibyte.
    #[test]
    fn tmux_draws_sixel_where_its_terminal_does() {
        let most = |said| through_tmux(said).map(|format| (format.protocol, format.most));

        let sixel = ProtocolType::Sixel;
        assert_eq!(
            most("256,RGB,sixel,title 5000\n"),
            Some((sixel, Some(5000)))
        );
        assert_eq!(most("sixel \n"), Some((sixel, Some(TMUX_TAKES))));
        assert_eq!(most("256,RGB,title 5000\n"), None);
        assert_eq!(most(" 5000\n"), None);
        assert_eq!(most(""), None);
    }

    #[test]
    fn a_window_that_gives_no_pixels_gives_no_cell() {
        let window = |width, height, columns, rows| WindowSize {
            rows,
            columns,
            width,
            height,
        };
        let cell = |window| cell_in(&window).map(|cell| (cell.width, cell.height));

        assert_eq!(cell(window(800, 512, 100, 32)), Some((8, 16)));
        assert_eq!(cell(window(0, 0, 100, 32)), None);
        assert_eq!(cell(window(800, 512, 0, 0)), None);
    }
}
