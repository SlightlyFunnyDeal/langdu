//! What the card draws: a blanked box, its border with the switcher and the
//! count of lines below on its foot, and its lines.

use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::text::{Line, Text};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_widgets::block::{Block, Padding};
use plurimus::ratatui_widgets::borders::BorderType;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::widget::TerminalWidget;
use rust_i18n::t;

use super::CROSS;
use crate::ui::chrome::overlay::{PADDING, blank};

/// What the popup draws: a blanked area, then its border and its lines.
///
/// The blanking is the point. A paragraph writes only the cells its own text
/// reaches, so without it the page underneath shows through wherever a line
/// falls short of the box.
#[derive(Debug)]
pub(super) struct Definition {
    /// What the foot says of the dictionaries holding the word.
    pub(super) switcher: Option<Line<'static>>,
    pub(super) has_cross: bool,
    pub(super) lines: Vec<Line<'static>>,
    /// Lines below the ones shown, which the border says are there.
    pub(super) more: usize,
}

impl TerminalWidget for Definition {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        blank(area, buffer);
        let mut block = Block::bordered()
            .border_type(BorderType::Rounded)
            .padding(Padding::horizontal(PADDING));
        if self.has_cross {
            block = block.title_top(Line::raw(CROSS).right_aligned());
        }
        if let Some(switcher) = &self.switcher {
            block = block.title_bottom(switcher.clone().left_aligned());
        }
        if self.more > 0 {
            let more = match self.more {
                1 => t!("popup.more.one", count = 1),
                more => t!("popup.more.other", count = more),
            };
            block = block.title_bottom(Line::raw(format!(" {more} ")).right_aligned());
        }
        let paragraph = Paragraph::new(Text::from(self.lines.clone())).block(block);
        Widget::render(&paragraph, area, buffer);
    }
}
