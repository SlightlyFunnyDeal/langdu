//! What a page picks out, and the widget that lays those marks over it.
//!
//! The marks are a list rather than a style per glyph because they
//! overlap: a reading marks the sentence being spoken, the word inside it
//! the voice has reached, and the reader's own focus, and which of two
//! overlapping marks a cell is drawn in has to be a rule rather than an
//! accident of order.

use std::ops::Range;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::Res;
use plurimus::raster::{HalfblockGrid, PixelGrid, blit_halfblocks};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::ratatui_core::style::Style;
use plurimus::widget::TerminalWidget;

use crate::reader::Sentence;

use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::theme::Theme;
use crate::ui::reading::layout::{Glyph, Orientation, Page, glyphs};
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::pictures::DrawnPicture;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::timeline::Spoken;

/// What a page needs of the reading beyond the text itself: how it is
/// drawn, and which of its sentences have been spoken.
#[derive(bevy_ecs::system::SystemParam)]
pub struct Marking<'w> {
    /// The styles every mark is drawn in.
    pub theme: Res<'w, Theme>,
    /// What has been spoken, which is what the dimming asks.
    pub cache: Res<'w, ClipCache>,
    /// Whether the characters are coloured by tone.
    pub preferences: Res<'w, Preferences>,
    /// Whether there is a voice to wait for.
    pub available: Res<'w, Available>,
}

impl Marking<'_> {
    fn is_toned(&self) -> bool {
        self.preferences.settings().tones
    }

    /// Whether any moved this frame.
    pub fn is_changed(&self) -> bool {
        self.theme.is_changed()
            || self.cache.is_changed()
            || self.preferences.is_changed()
            || self.available.is_changed()
    }

    /// The characters `drawn` holds, each in its tone's colour, or none
    /// while the page is not coloured by tone.
    pub fn tone_marks(&self, reading: &Reading, drawn: &Range<usize>) -> Vec<Highlight> {
        if !self.is_toned() {
            return Vec::new();
        }
        reading
            .syllables_over(drawn)
            .iter()
            .filter_map(|syllable| {
                let style = self.theme.tones[usize::from(syllable.tone? - 1)];
                Some((syllable.span.clone(), style))
            })
            .collect()
    }

    /// The marks that colour text, which a tone's colour would vanish
    /// under: the dimming becomes a dimming of the tone's own colour, and
    /// the sentence being read is set in bold rather than green.
    fn reading_styles(&self) -> (Style, Style) {
        if self.is_toned() {
            return (self.theme.toned_unspoken, self.theme.toned_playing);
        }
        (self.theme.unspoken, self.theme.playing)
    }
}

/// The sentences the page draws that no clip answers for yet, and none where
/// there is no voice to speak them.
///
/// Walked from the first sentence the page holds rather than filtered over
/// the chapter, since this runs again every time a clip lands and a chapter
/// is thousands of sentences long.
fn unspoken<'a>(
    reading: &'a Reading,
    marking: &'a Marking,
    drawn: &'a Range<usize>,
) -> impl Iterator<Item = Range<usize>> + 'a {
    let document = reading.document();
    let from = document.sentence_at(drawn.start).unwrap_or(0);
    document.sentences()[from..]
        .iter()
        .take_while(|sentence| marking.available.has_voice && sentence.span().start < drawn.end)
        .filter(|sentence| !marking.cache.holds(reading.word(&sentence.span())))
        .map(Sentence::span)
}

/// A span of the text drawn in a style of its own.
pub type Highlight = (Range<usize>, Style);

/// What a page picks out, widest first: a later mark lies over an earlier
/// one, so the sentence carries the focus inside it and the word the voice
/// has reached wins over both.
pub fn highlights(
    focused: &Focused,
    spoken: &Spoken,
    marking: &Marking,
    drawn: Range<usize>,
) -> Vec<Highlight> {
    let theme = *marking.theme;
    let (unspoken_style, playing_style) = marking.reading_styles();
    // The dimming first and widest: it says what the page is still waiting
    // for, which everything else on it lies over.
    let mut marks: Vec<Highlight> = unspoken(focused.reading(), marking, &drawn)
        .map(|span| (span, unspoken_style))
        .collect();
    // Then the headings, being what the text says about itself rather than
    // what a reading is doing to it, and only the ones this page draws.
    marks.extend(
        focused
            .headings_over(drawn)
            .map(|span| (span, theme.heading)),
    );
    let reading = [
        (spoken.sentence().cloned(), playing_style),
        (focused.span(), theme.focus),
        (spoken.word().cloned(), theme.playing_word),
    ];
    marks.extend(
        reading
            .into_iter()
            .filter_map(|(span, style)| Some((span?, style))),
    );
    marks
}

/// One page of text, ready to draw.
#[derive(Debug, Default)]
pub struct PageView {
    glyphs: Vec<Glyph>,
    highlights: Vec<Highlight>,
    tones: Vec<Highlight>,
    pictures: Vec<DrawnPicture>,
}

impl PageView {
    /// The glyphs of `page`, placed, with `highlights` picked out.
    #[must_use]
    pub fn new(
        text: &str,
        page: &Page,
        orientation: Orientation,
        highlights: Vec<Highlight>,
    ) -> Self {
        Self {
            glyphs: glyphs(text, page, orientation),
            highlights,
            tones: Vec::new(),
            pictures: Vec::new(),
        }
    }

    /// The same, each character of `tones` in its tone's colour beneath
    /// every mark. In reading order, which is what finds a glyph's tone.
    #[must_use]
    pub fn with_tones(mut self, tones: Vec<Highlight>) -> Self {
        self.tones = tones;
        self
    }

    /// The same, drawing `pictures` where the page placed them.
    #[must_use]
    pub fn with_pictures(mut self, pictures: Vec<DrawnPicture>) -> Self {
        self.pictures = pictures;
        self
    }

    /// How a glyph is drawn: the last mark covering it, since a later one
    /// lies over an earlier, laid over its tone's colour. A mark of the
    /// layout's own belongs to no byte and so is picked out by nothing.
    fn style_at(&self, byte: Option<usize>) -> Style {
        let Some(byte) = byte else {
            return Style::new();
        };
        let mark = self
            .highlights
            .iter()
            .rev()
            .find(|(span, _)| span.contains(&byte))
            .map_or_else(Style::new, |(_, style)| *style);
        self.tone_at(byte).patch(mark)
    }

    /// The colour of the tone `byte` is read in, by a binary search: one
    /// glyph in a hundred is not a scan of the page per glyph.
    fn tone_at(&self, byte: usize) -> Style {
        let at = self.tones.partition_point(|(span, _)| span.end <= byte);
        self.tones
            .get(at)
            .filter(|(span, _)| span.contains(&byte))
            .map_or_else(Style::new, |(_, style)| *style)
    }
}

impl TerminalWidget for PageView {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        // The blanks too: the window grounds a row drawn whole as one
        // rectangle, and one with gaps as a rectangle for each glyph.
        for position in area.intersection(buffer.area).positions() {
            buffer[position].set_symbol(" ");
        }
        for glyph in &self.glyphs {
            let position = Position::new(area.x + glyph.position.x, area.y + glyph.position.y);
            if !area.contains(position) {
                continue;
            }
            let Some(cell) = buffer.cell_mut(position) else {
                continue;
            };
            let style = self.style_at(glyph.byte);
            cell.set_char(glyph.symbol);
            cell.set_style(style);
            // A wide glyph owns the cell beside it; the empty symbol is
            // what marks a continuation for the presenter's diff, and the
            // style has to reach it or half the glyph goes unlit.
            if glyph.width > 1
                && let Some(trailing) = buffer.cell_mut(Position::new(position.x + 1, position.y))
            {
                trailing.set_symbol("");
                trailing.set_style(style);
            }
        }
        for picture in &self.pictures {
            draw_picture(picture, area, buffer);
        }
    }
}

/// Draws `picture` in half-blocks, a pixel to each half of a cell, over the
/// page that starts at `area`.
fn draw_picture(picture: &DrawnPicture, area: Rect, buffer: &mut Buffer) {
    let cells = Rect {
        x: area.x + picture.area.x,
        y: area.y + picture.area.y,
        ..picture.area
    };
    let (width, height) = picture.pixels.dimensions();
    let pixels = PixelGrid::rgba8(picture.pixels.as_raw(), width as usize, height as usize);
    let mut grid = HalfblockGrid::new(cells);
    let fit = grid.subcell_area();
    blit_halfblocks(&mut grid, &pixels, fit);
    grid.resolve_into(buffer);
}

#[cfg(test)]
mod tests {
    use plurimus::ratatui_core::buffer::{Buffer, Cell};
    use plurimus::ratatui_core::layout::Rect;
    use plurimus::ratatui_core::style::{Color, Modifier, Style};
    use plurimus::widget::TerminalWidget;

    use super::PageView;
    use crate::ui::chrome::theme::Theme;
    use crate::ui::reading::layout::{Laid, Orientation, paginate};
    use crate::ui::test_harness::{
        answer_speech, character, headless_app, mark_of, page_mark_at, press_key, queue_text,
        read_text, settle, voiced, without_voice,
    };

    /// The page draws every cell it is given, the blanks between glyphs too,
    /// and leaves the ground it is drawn over as it was.
    #[test]
    fn a_page_draws_its_blank_cells_over_the_same_ground() {
        let text = "今天";
        let area = Rect::new(1, 1, 8, 2);
        let words = [0..3, 3..6];
        let laid = Laid {
            words: &words,
            blocks: &[],
            syllables: None,
        };
        let pages = paginate(text, laid, area, Orientation::Horizontal, &|_| None);
        let view = PageView::new(text, &pages[0], Orientation::Horizontal, Vec::new());
        let ground = Style::new().bg(Color::Blue);
        let mut buffer = Buffer::filled(Rect::new(0, 0, 10, 4), Cell::new("x"));
        buffer.set_style(buffer.area, ground);

        view.render(area, &mut buffer);

        for position in buffer.area.positions() {
            let is_left = buffer[position].symbol() == "x";
            assert_eq!(is_left, !area.contains(position), "{position}");
            assert_eq!(buffer[position].bg, Color::Blue, "{position}");
        }
    }

    /// The tone key colours a character by the tone its word reads it in,
    /// beneath the dimming, which still says the sentence has no audio.
    #[test]
    fn the_tone_toggle_colours_a_character_by_its_tone() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。");
        let theme = *app.world().resource::<Theme>();
        let falling = theme.tones[3].fg;
        let qi = "今天天".len();
        assert_ne!(
            page_mark_at(&app, qi).0,
            falling,
            "coloured before the toggle"
        );

        press_key(&mut app, character('c'));

        let (colour, modifiers) = page_mark_at(&app, qi);
        assert_eq!(colour, falling, "氣 is not in the fourth tone's colour");
        assert!(modifiers.contains(Modifier::DIM), "the dimming went");
        press_key(&mut app, character('c'));
        assert_ne!(page_mark_at(&app, qi).0, falling, "still coloured after");
    }

    /// The page says what the reader is still waiting for: a sentence with
    /// no clip behind it yet is dimmed, and stops being when one lands.
    #[test]
    fn a_sentence_with_no_audio_is_dimmed_until_it_has_some() {
        let mut app = voiced(headless_app());
        queue_text(&mut app, "今天天氣很好。你好世界。");
        settle(&mut app);
        let theme = *app.world().resource::<Theme>();

        // Not the focused word, which carries the reader's own mark over
        // whatever the audio says about the sentence around it.
        assert_eq!(
            page_mark_at(&app, 6),
            mark_of(theme.unspoken),
            "an unspoken sentence was not dimmed"
        );

        answer_speech(&mut app);
        answer_speech(&mut app);
        settle(&mut app);

        assert_ne!(
            page_mark_at(&app, 6),
            mark_of(theme.unspoken),
            "a sentence stayed dimmed after its clip landed"
        );
    }

    /// With no voice nothing is waited for, so the text is in its full colour,
    /// toned or not.
    #[test]
    fn nothing_is_dimmed_with_no_voice() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。你好世界。");
        let theme = *app.world().resource::<Theme>();
        assert_eq!(page_mark_at(&app, 6), mark_of(theme.unspoken));

        without_voice(&mut app);
        settle(&mut app);

        assert_ne!(page_mark_at(&app, 6), mark_of(theme.unspoken));
        press_key(&mut app, character('c'));
        let (_, modifiers) = page_mark_at(&app, 6);
        assert!(!modifiers.contains(Modifier::DIM), "its tone is dimmed");
    }

    /// Colour rather than an underline, so the reading and the reader's own
    /// focus do not compete for the same effect.
    #[test]
    fn the_sentence_being_played_is_picked_out_in_colour() {
        let mut app = voiced(headless_app());
        queue_text(&mut app, "今天天氣很好。你好世界。");
        answer_speech(&mut app);
        answer_speech(&mut app);
        press_key(&mut app, character(' '));
        settle(&mut app);
        let theme = *app.world().resource::<Theme>();

        // The focus and the voice both stand on 今天, so the word carries
        // the reading's colour and the focus's own mark together; 天氣
        // after it is the same sentence but not the same word.
        assert_eq!(page_mark_at(&app, 0), mark_of(theme.playing_word));
        assert_eq!(page_mark_at(&app, 6), mark_of(theme.playing));
    }

    /// Under tone colours the sentence being played is set in bold, its
    /// characters keeping their tones, while the word the voice is on keeps
    /// its own colour over the tone's.
    #[test]
    fn the_sentence_being_played_is_bold_under_tone_colours() {
        let mut app = voiced(headless_app());
        queue_text(&mut app, "今天天氣很好。你好世界。");
        answer_speech(&mut app);
        answer_speech(&mut app);
        press_key(&mut app, character('c'));
        press_key(&mut app, character(' '));
        settle(&mut app);
        let theme = *app.world().resource::<Theme>();

        let (colour, modifiers) = page_mark_at(&app, "今天".len());
        assert_eq!(colour, theme.tones[0].fg, "天 lost its first tone's colour");
        assert!(
            modifiers.contains(Modifier::BOLD),
            "the sentence is not bold"
        );
        assert_eq!(page_mark_at(&app, 0), mark_of(theme.playing_word));
    }

    /// Playback marks a sentence and a word inside it at once, so which of
    /// two overlapping marks a cell is drawn in is a rule rather than an
    /// accident of order.
    #[test]
    fn a_later_highlight_lies_over_an_earlier_one() {
        let text = "今天天氣";
        let area = Rect::new(0, 0, 20, 4);
        let words = [0..6, 6..12];
        let laid = Laid {
            words: &words,
            blocks: &[],
            syllables: None,
        };
        let pages = paginate(text, laid, area, Orientation::Horizontal, &|_| None);
        let theme = Theme::new();
        let underlined = Style::new().add_modifier(Modifier::UNDERLINED);
        let view = PageView::new(
            text,
            &pages[0],
            Orientation::Horizontal,
            vec![(0..12, underlined), (6..12, theme.focus)],
        );

        let mut buffer = Buffer::empty(area);
        view.render(area, &mut buffer);

        let marked = |x| buffer.cell((x, 0)).expect("a drawn cell").style();
        assert_eq!(
            marked(0).add_modifier,
            Modifier::UNDERLINED,
            "the wider mark was lost"
        );
        assert_eq!(
            marked(4).bg,
            theme.focus.bg,
            "the narrower mark did not win"
        );
    }
}
