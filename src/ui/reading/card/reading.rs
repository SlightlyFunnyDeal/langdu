//! What the card says of a word's readings: as the dictionary shown gives
//! them, in zhuyin, both or neither.

use crate::client::settings::CardReading;
use crate::dictionary::EntryRef;
use crate::reader::{Found, is_zhuyin, render_pinyin, syllables_in, tone_of, zhuyin};
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::Span;

use super::Head;
use crate::ui::chrome::theme::Theme;

/// The readings the shown dictionary gives a word, and how they are drawn.
pub(super) struct Readings<'a> {
    shown: &'a Found<'a>,
    word: &'a str,
    /// Each reading its entries have, once, in their order.
    each: Vec<&'a str>,
    choice: CardReading,
    tones: Tones,
    theme: &'a Theme,
}

impl<'a> Readings<'a> {
    pub(super) fn of(shown: &'a Found<'a>, head: &Head<'a>, theme: &'a Theme) -> Self {
        let mut each = Vec::new();
        for reading in shown.entries.iter().filter_map(|entry| entry.reading()) {
            if !each.contains(&reading) {
                each.push(reading);
            }
        }
        Self {
            shown,
            word: head.word,
            each,
            choice: head.reading,
            tones: Tones::of(shown, head.is_toned),
            theme,
        }
    }

    /// What follows the word in the heading: every reading, joined by ` · `.
    /// Two that come to one in zhuyin, as Qīng and qīng do, are given once.
    pub(super) fn heading(&self) -> Vec<Span<'static>> {
        if self.choice == CardReading::None {
            return Vec::new();
        }
        let mut drawn: Vec<Vec<Span<'static>>> = Vec::new();
        for reading in &self.each {
            let reading = self.drawn(reading);
            if !drawn.contains(&reading) {
                drawn.push(reading);
            }
        }
        let gaps = std::iter::once("  ").chain(std::iter::repeat(" · "));
        gaps.zip(drawn)
            .flat_map(|(gap, reading)| std::iter::once(Span::raw(gap)).chain(reading))
            .collect()
    }

    /// The line the body opens with: the zhuyin of a word read one way, where
    /// it is wanted beside the reading in the heading. Empty where there is
    /// none, or the dictionary prints its own.
    pub(super) fn opening(&self) -> Vec<Span<'static>> {
        match self.each[..] {
            [reading]
                if self.choice == CardReading::Both
                    && !self.shown.entries.iter().any(opens_in_zhuyin) =>
            {
                self.zhuyin(reading).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// The line `entry`'s senses stand under where the word is read more than
    /// one way. Empty where there is none, or it would say again the zhuyin
    /// the entry opens with.
    pub(super) fn label(&self, entry: &EntryRef<'_>) -> Vec<Span<'static>> {
        let Some(reading) = entry.reading().filter(|_| self.each.len() > 1) else {
            return Vec::new();
        };
        match self.choice {
            CardReading::None => Vec::new(),
            CardReading::Zhuyin if opens_in_zhuyin(entry) => Vec::new(),
            CardReading::Both if !opens_in_zhuyin(entry) => {
                let mut spans = self.drawn(reading);
                if let Some(zhuyin) = self.zhuyin(reading) {
                    spans.push(Span::raw("  "));
                    spans.extend(zhuyin);
                }
                spans
            }
            _ => self.drawn(reading),
        }
    }

    /// `reading` as the heading gives it: in zhuyin where that takes its
    /// place and it has some, and otherwise as the dictionary has it.
    fn drawn(&self, reading: &str) -> Vec<Span<'static>> {
        let zhuyin = match self.choice {
            CardReading::Zhuyin => self.zhuyin(reading),
            _ => None,
        };
        zhuyin.unwrap_or_else(|| toned(reading, self.tones, self.theme))
    }

    /// `reading` in zhuyin, each syllable in its tone's colour as its pinyin
    /// is. `None` where it is not pinyin, or its syllables cannot be told.
    fn zhuyin(&self, reading: &str) -> Option<Vec<Span<'static>>> {
        if self.tones == Tones::AsWritten {
            return None;
        }
        let mut spans = Vec::new();
        for syllable in syllables_in(reading, self.word)? {
            // 兒's r stands against the syllable it ends.
            if !spans.is_empty() && !matches!(syllable, "r" | "r5") {
                spans.push(Span::raw(" "));
            }
            let written = zhuyin(syllable).unwrap_or_else(|| syllable.to_owned());
            spans.push(Span::styled(
                written,
                tone_style(syllable, self.tones, self.theme),
            ));
        }
        Some(spans)
    }
}

/// Whether the first line of `entry`'s own text is zhuyin, as the ministry's
/// dictionaries have it.
fn opens_in_zhuyin(entry: &EntryRef<'_>) -> bool {
    (entry.lines().next()).is_some_and(|line| is_zhuyin(&line.text()))
}

/// How a dictionary's readings are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tones {
    /// Pinyin, rendered with tone marks, each syllable in its tone's colour.
    Coloured,
    /// Pinyin, rendered with tone marks, in the heading's colour.
    Plain,
    /// Something other than pinyin, drawn as it is written.
    AsWritten,
}

impl Tones {
    /// How `shown`'s readings are drawn, the page's tones on or off.
    const fn of(shown: &Found<'_>, is_toned: bool) -> Self {
        match shown.is_as_written {
            true => Self::AsWritten,
            false if is_toned => Self::Coloured,
            false => Self::Plain,
        }
    }
}

/// A reading as spans. Pinyin is rendered with tone marks and, where
/// coloured, each syllable in its tone's colour: by its number, or by its
/// one mark. A syllable whose tone cannot be told, such as a 反切 or
/// syllables run together, is drawn in the heading's colour, and so is the
/// whole of a reading that is not pinyin, untouched.
pub(super) fn toned(reading: &str, tones: Tones, theme: &Theme) -> Vec<Span<'static>> {
    if tones == Tones::AsWritten {
        return vec![Span::styled(reading.to_owned(), theme.heading)];
    }
    let mut spans = Vec::new();
    for (which, syllable) in reading.split(' ').enumerate() {
        if which > 0 {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            render_pinyin(syllable),
            tone_style(syllable, tones, theme),
        ));
    }
    spans
}

/// The style of a syllable of pinyin: its tone's, where the tones are
/// coloured and it says which it is, and otherwise the heading's.
fn tone_style(syllable: &str, tones: Tones, theme: &Theme) -> Style {
    match tone_of(syllable) {
        Some(tone) if tones == Tones::Coloured => theme.tones[usize::from(tone - 1)],
        _ => theme.heading,
    }
}
