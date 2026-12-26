//! What the dictionary card says: a heading of the word and its readings,
//! one dictionary's entries at a time with each line styled as its
//! dictionary set it, and a switcher on its foot through the dictionaries
//! holding the word.

use std::ops::Range;

use crate::client::settings::CardReading;
use crate::common::command::IN_A_PAGE;
use crate::dictionary::RunKind;
use crate::reader::Found;
use bevy_ecs::prelude::Resource;
use plurimus::ratatui_core::style::{Modifier, Style};
use plurimus::ratatui_core::text::{Line, Span};
use rust_i18n::t;

use crate::ui::chrome::theme::Theme;
use crate::ui::reading::saved::SAVED_MARK;
use crate::ui::reading::wrap::wrapped;
use crate::ui::text::{ELLIPSIS, clipped_end, display_width, truncated};

/// What one level of a dictionary's indent is drawn as.
const INDENT: &str = "  ";

/// The dictionary the card was last switched to, which it keeps showing
/// for every word that dictionary holds.
#[derive(Debug, Default, Resource)]
pub struct Chosen(pub Option<String>);

/// Which of `found` the card shows: the chosen dictionary where it holds
/// the word, and otherwise the first.
#[must_use]
pub fn shown(found: &[Found<'_>], chosen: &Chosen) -> usize {
    chosen
        .0
        .as_deref()
        .and_then(|name| found.iter().position(|found| found.dictionary == name))
        .unwrap_or(0)
}

/// The dictionary one along from the one shown, round from the last to the
/// first; none where nothing holds the word.
#[must_use]
pub fn stepped(found: &[Found<'_>], chosen: &Chosen, is_forward: bool) -> Option<String> {
    let count = found.len();
    if count == 0 {
        return None;
    }
    let at = shown(found, chosen);
    let next = if is_forward {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    };
    Some(found[next].dictionary.to_owned())
}

/// The switcher on the card's foot: what it says, and where its parts are.
#[derive(Debug)]
pub struct Switcher {
    /// ` ‹ name  n/N › `, or ` name ` where one dictionary holds the word.
    pub line: Line<'static>,
    /// The columns, from its start, each of its parts takes.
    pub places: Places,
}

/// The columns of the switcher's parts, from its start.
#[derive(Debug, Clone)]
pub struct Places {
    /// The `‹` stepping back, where there is more than one dictionary.
    pub back: Option<Range<u16>>,
    /// The name, which opens the list of them.
    pub name: Range<u16>,
    /// The `›` stepping on, where there is more than one dictionary.
    pub on: Option<Range<u16>>,
}

/// How many cells of a dictionary's name the switcher keeps.
const NAME_COLUMNS: u16 = 16;

/// The switcher for `found`, the one at `at` named. None where nothing
/// holds the word.
#[must_use]
pub fn switcher(found: &[Found<'_>], at: usize, theme: &Theme) -> Option<Switcher> {
    let shown = found.get(at)?;
    let name = clipped_end(shown.dictionary, NAME_COLUMNS);
    let mut spans = vec![Span::raw(" ")];
    let mut column = 1;
    let mut part = |spans: &mut Vec<Span<'static>>, text: String, style: Style| {
        let from = column;
        column += display_width(&text);
        spans.push(Span::styled(text, style));
        from..column
    };
    let is_several = found.len() > 1;
    let back = is_several.then(|| part(&mut spans, ARROW_BACK.to_owned(), theme.sense_number));
    if is_several {
        part(&mut spans, " ".to_owned(), Style::default());
    }
    let name = part(&mut spans, name, theme.heading);
    let on = is_several.then(|| {
        let count = format!("  {}/{} ", at + 1, found.len());
        part(&mut spans, count, theme.doc);
        part(&mut spans, ARROW_ON.to_owned(), theme.sense_number)
    });
    spans.push(Span::raw(" "));
    Some(Switcher {
        line: Line::from(spans),
        places: Places { back, name, on },
    })
}

/// What steps the switcher back, and on.
const ARROW_BACK: &str = "‹";
const ARROW_ON: &str = "›";

/// What the card's heading marks: the word, whether it is saved, and the
/// readings the shown dictionary gives it.
#[derive(Debug)]
pub struct Head<'a> {
    /// The word looked up.
    pub word: &'a str,
    /// Whether it is among the saved words.
    pub is_saved: bool,
    /// Whether readings are drawn in their tones' colours, as the page is.
    pub is_toned: bool,
    /// What is shown of a reading.
    pub reading: CardReading,
}

/// What the card's heading ends with, which a click says the word with:
/// nothing in a page, which has no recordings to say it by.
pub const SPEAK_MARK: &str = if IN_A_PAGE { "" } else { "🔊" };

/// The card's heading, `width` cells across: ★ where the word is saved,
/// the word in bold, the shown dictionary's readings joined by ` · `, and
/// [`SPEAK_MARK`] at the right. Cut with `…` where it does not fit.
#[must_use]
pub fn heading(
    head: &Head<'_>,
    found: &[Found<'_>],
    at: usize,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let speak = SPEAK_MARK;
    let mut spans = Vec::new();
    if head.is_saved {
        spans.push(Span::styled(format!("{SAVED_MARK} "), theme.heading));
    }
    spans.push(Span::styled(head.word.to_owned(), theme.heading));
    if let Some(shown) = found.get(at) {
        spans.extend(Readings::of(shown, head, theme).heading());
    }
    let room = width.saturating_sub(display_width(speak) + 1);
    let mut spans = cut_to(spans, room);
    let used: u16 = spans.iter().map(|span| display_width(&span.content)).sum();
    spans.push(Span::raw(" ".repeat(usize::from(
        width.saturating_sub(used + display_width(speak)),
    ))));
    spans.push(Span::raw(speak.to_owned()));
    Line::from(spans)
}

/// `spans` cut to `width` cells, ending in `…` where any were cut.
fn cut_to(spans: Vec<Span<'static>>, width: u16) -> Vec<Span<'static>> {
    let whole: u16 = spans.iter().map(|span| display_width(&span.content)).sum();
    if whole <= width {
        return spans;
    }
    let mut room = width.saturating_sub(display_width(ELLIPSIS));
    let mut kept = Vec::new();
    for span in spans {
        let cells = display_width(&span.content);
        if cells <= room {
            room -= cells;
            kept.push(span);
            continue;
        }
        let cut = truncated(&span.content, room).trim_end();
        kept.push(Span::styled(format!("{cut}{ELLIPSIS}"), span.style));
        return kept;
    }
    kept
}

/// What the shown dictionary holds: each entry's lines, indented and wrapped
/// to `width` with their styles kept, under its reading where the
/// dictionary gives the word more than one and `head` shows readings.
#[must_use]
pub fn body(
    found: &[Found<'_>],
    at: usize,
    (head, width): (&Head<'_>, u16),
    theme: &Theme,
) -> Vec<Line<'static>> {
    let Some(shown) = found.get(at) else {
        return vec![Line::raw(t!("popup.unknown").into_owned())];
    };
    let readings = Readings::of(shown, head, theme);
    let mut lines: Vec<(String, Vec<(Style, String)>)> = Vec::new();
    let opening = readings.opening();
    if !opening.is_empty() {
        lines.push((String::new(), runs_of(opening)));
    }
    for (which, entry) in shown.entries.iter().enumerate() {
        // A reading heading an entry sets it apart; otherwise a blank line.
        let label = readings.label(entry);
        if which > 0 || !label.is_empty() {
            lines.push((String::new(), runs_of(label)));
        }
        for line in entry.lines() {
            let runs = (line.runs.iter())
                .map(|run| (style_of(run.kind, theme), run.text.to_owned()))
                .collect();
            lines.push((INDENT.repeat(line.indent.into()), runs));
        }
    }
    lines
        .iter()
        .flat_map(|(indent, runs)| indented(indent, runs, width, theme.sense_number))
        .collect()
}

fn runs_of(spans: Vec<Span<'static>>) -> Vec<(Style, String)> {
    (spans.into_iter())
        .map(|span| (span.style, span.content.into_owned()))
        .collect()
}

/// `runs` wrapped to what `width` leaves after `indent`, and each line of
/// them set in by it: the wrap breaks at spaces, so an indent written into
/// the text would be the first thing it dropped. A sense number opening the
/// line hangs before it in `number`'s style, the wrapped lines set in under
/// the text after it.
fn indented(
    indent: &str,
    runs: &[(Style, String)],
    width: u16,
    number: Style,
) -> Vec<Line<'static>> {
    let (marker, runs) = numbered(runs);
    let mut lead = Vec::new();
    if !indent.is_empty() {
        lead.push(Span::raw(indent.to_owned()));
    }
    if let Some(marker) = marker {
        lead.push(Span::styled(marker, number));
        lead.push(Span::raw(" "));
    }
    let set_in: u16 = lead.iter().map(|span| display_width(&span.content)).sum();
    let mut wrapped = wrap_styled(&runs, width.saturating_sub(set_in).max(1));
    for (at, line) in wrapped.iter_mut().enumerate() {
        let prefix = match at {
            0 => lead.clone(),
            _ if set_in > 0 => vec![Span::raw(" ".repeat(usize::from(set_in)))],
            _ => Vec::new(),
        };
        line.spans.splice(0..0, prefix);
    }
    wrapped
}

/// The sense number `runs` open with, and the runs past it.
fn numbered(runs: &[(Style, String)]) -> (Option<String>, Vec<(Style, String)>) {
    let Some(((style, first), rest)) = runs.split_first() else {
        return (None, Vec::new());
    };
    let Some(cut) = sense_number(first) else {
        return (None, runs.to_vec());
    };
    let after = first[cut..].trim_start();
    let mut kept = Vec::with_capacity(runs.len());
    if !after.is_empty() {
        kept.push((*style, after.to_owned()));
    }
    kept.extend(rest.iter().cloned());
    (Some(first[..cut].to_owned()), kept)
}

/// How many bytes of `text` its opening sense number takes: `1.` or `1、`
/// after digits, `(1)` or `（1）`, or a circled number. A decimal, such as
/// `1.5`, is no sense number.
fn sense_number(text: &str) -> Option<usize> {
    let first = text.chars().next()?;
    if ('①'..='⑳').contains(&first) {
        return Some(first.len_utf8());
    }
    let (open, close) = match first {
        '(' => (1, ')'),
        '（' => ('（'.len_utf8(), '）'),
        _ => (0, '.'),
    };
    let digits = text[open..]
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    if digits == 0 {
        return None;
    }
    let after = &text[open + digits..];
    let closed = after.chars().next()?;
    let is_closed = if open > 0 {
        closed == close
    } else {
        matches!(closed, '.' | '、')
    };
    let past = &after[closed.len_utf8()..];
    let is_decimal = closed == '.'
        && past
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_digit());
    (is_closed && !is_decimal).then_some(open + digits + closed.len_utf8())
}

/// How a run of `kind` is drawn.
fn style_of(kind: RunKind, theme: &Theme) -> Style {
    match kind {
        RunKind::Plain => Style::default(),
        RunKind::Label => theme.doc,
        RunKind::Example => Style::default().add_modifier(Modifier::ITALIC),
        RunKind::Reference => Style::default().add_modifier(Modifier::UNDERLINED),
        RunKind::Emphasis => Style::default().add_modifier(Modifier::BOLD),
    }
}

/// One line of runs wrapped to `width`, each piece in its run's style.
///
/// The wrap drops only the spaces it breaks at, so each character of what
/// it gives back is found in the runs by walking past those.
fn wrap_styled(runs: &[(Style, String)], width: u16) -> Vec<Line<'static>> {
    let text: String = runs.iter().map(|(_, text)| text.as_str()).collect();
    let styled: Vec<(char, Style)> = runs
        .iter()
        .flat_map(|(style, text)| text.chars().map(move |character| (character, *style)))
        .collect();
    let mut at = 0;
    wrapped(&[text], width)
        .into_iter()
        .map(|piece| {
            let mut spans = Vec::new();
            let mut current = String::new();
            let mut style = None;
            for character in piece.chars() {
                while styled.get(at).is_some_and(|&(held, _)| held != character) {
                    at += 1;
                }
                let held = styled
                    .get(at)
                    .map_or_else(Style::default, |&(_, held)| held);
                at += 1;
                if style.is_some_and(|style| style != held) {
                    spans.push(Span::styled(
                        std::mem::take(&mut current),
                        style.unwrap_or_default(),
                    ));
                }
                style = Some(held);
                current.push(character);
            }
            if let Some(style) = style {
                spans.push(Span::styled(current, style));
            }
            Line::from(spans)
        })
        .collect()
}

mod reading;

use reading::Readings;

#[cfg(test)]
mod tests;
