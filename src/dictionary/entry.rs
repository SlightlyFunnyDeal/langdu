//! One entry as a dictionary keeps it: a record in the dictionary's one
//! text, and the borrowed view a lookup answers with.
//!
//! A record is its headwords, then its reading, then its body:
//!
//! ```text
//! 朗讀 U+1F 朗读 U+1E lang3 du2 U+1E U+01 0 U+02 p to read aloud
//! ```
//!
//! A body line starts with [`LINE`] and its indent as a digit, and a run
//! with [`RUN`] and its kind as a letter. [`Body`] strips every control
//! character but tab from what it is given, so no mark comes from a file.

/// Between one headword and the next.
pub(crate) const HEADWORD: char = '\u{1F}';
/// Between the headwords, the reading, and the body.
pub(crate) const FIELD: char = '\u{1E}';
/// Starts a body line; the indent follows as one digit.
const LINE: char = '\u{01}';
/// Starts a run; its kind follows as one letter.
const RUN: char = '\u{02}';
/// The deepest indent a line keeps; anything deeper is drawn at this one.
pub const MAX_INDENT: u8 = 9;

/// What a run of a body is, which a frontend draws as a style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// Text with no role.
    Plain,
    /// A grammatical or usage label: `adv.`, `TW`, `wr.`.
    Label,
    /// A sentence showing the word in use.
    Example,
    /// Another headword this entry points to.
    Reference,
    /// Text the dictionary set apart by style alone.
    Emphasis,
}

impl RunKind {
    const ALL: [Self; 5] = [
        Self::Plain,
        Self::Label,
        Self::Example,
        Self::Reference,
        Self::Emphasis,
    ];

    const fn mark(self) -> char {
        match self {
            Self::Plain => 'p',
            Self::Label => 'l',
            Self::Example => 'e',
            Self::Reference => 'r',
            Self::Emphasis => 'm',
        }
    }

    fn marked(mark: char) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.mark() == mark)
            .unwrap_or(Self::Plain)
    }
}

/// A body being written, a line and a run at a time. Its lines are held
/// until the text is asked for, so their indents can be measured first: a
/// dictionary that indents every sense one level, as DSL's `[m1]` and HTML's
/// padding do, is drawn from the left edge rather than a level in.
#[derive(Debug, Default)]
pub struct Body {
    lines: Vec<(u8, Vec<(RunKind, String)>)>,
    indent: u8,
    is_line_open: bool,
}

impl Body {
    /// An empty body.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a line at `indent`, which every later line keeps until the
    /// next call. A line nothing is written to is not kept.
    pub fn line(&mut self, indent: u8) {
        self.indent = indent.min(MAX_INDENT);
        self.is_line_open = false;
    }

    /// Adds `text` as a run of `kind`. A newline in it starts a line at the
    /// current indent; every other control character but tab is dropped.
    pub fn push(&mut self, kind: RunKind, text: &str) {
        for (at, piece) in text.split('\n').enumerate() {
            if at > 0 {
                self.is_line_open = false;
            }
            if piece.chars().all(is_dropped) {
                continue;
            }
            if !self.is_line_open {
                self.lines.push((self.indent, Vec::new()));
                self.is_line_open = true;
            }
            let kept = piece.chars().filter(|&character| !is_dropped(character));
            let runs = &mut self.lines.last_mut().expect("a line was opened").1;
            match runs.last_mut() {
                Some((last, written)) if *last == kind => written.extend(kept),
                _ => runs.push((kind, kept.collect())),
            }
        }
    }

    /// The body as a record keeps it: every line moved left by the
    /// shallowest one's indent, and each line's ends trimmed of the spaces
    /// markup leaves behind. Empty where nothing but spaces was written.
    pub(crate) fn into_text(self) -> String {
        let indents = self.lines.iter().map(|&(indent, _)| indent);
        let shallowest = indents.min().unwrap_or(0);
        let mut text = String::new();
        for (indent, mut runs) in self.lines {
            trim_ends(&mut runs);
            if runs.is_empty() {
                continue;
            }
            text.push(LINE);
            text.push(char::from(b'0' + indent - shallowest));
            for (kind, run) in &runs {
                text.push(RUN);
                text.push(kind.mark());
                text.push_str(run);
            }
        }
        text
    }
}

/// Drops the spaces at a line's two ends, and any run left empty.
fn trim_ends(runs: &mut Vec<(RunKind, String)>) {
    if let Some((_, first)) = runs.first_mut() {
        *first = first.trim_start().to_owned();
    }
    if let Some((_, last)) = runs.last_mut() {
        last.truncate(last.trim_end().len());
    }
    runs.retain(|(_, run)| !run.is_empty());
}

/// Whether a character never reaches a record: every control character but
/// tab, which is how a mark is kept from arriving inside a file.
const fn is_dropped(character: char) -> bool {
    character.is_control() && character != '\t'
}

/// What a headword or reading keeps of its source: its text, less every
/// control character.
pub(crate) fn cleaned(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect()
}

/// One entry, borrowed from the dictionary that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryRef<'a> {
    record: &'a str,
}

impl<'a> EntryRef<'a> {
    pub(crate) const fn new(record: &'a str) -> Self {
        Self { record }
    }

    fn fields(self) -> (&'a str, &'a str, &'a str) {
        let mut fields = self.record.splitn(3, FIELD);
        let headwords = fields.next().unwrap_or_default();
        let reading = fields.next().unwrap_or_default();
        let body = fields.next().unwrap_or_default();
        (headwords, reading, body)
    }

    /// Its headwords, the first as the file gives it first: a Traditional
    /// form before its Simplified one, where the file holds both.
    pub fn headwords(self) -> impl Iterator<Item = &'a str> {
        self.fields().0.split(HEADWORD)
    }

    /// Its reading, as the file gives it: numbered pinyin, marked pinyin, or
    /// whatever else the dictionary writes.
    #[must_use]
    pub fn reading(self) -> Option<&'a str> {
        Some(self.fields().1).filter(|reading| !reading.is_empty())
    }

    /// Its body, a line at a time.
    pub fn lines(self) -> impl Iterator<Item = Line<'a>> {
        self.fields()
            .2
            .split(LINE)
            .filter(|line| !line.is_empty())
            .map(Line::parsed)
    }
}

/// One line of an entry's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line<'a> {
    /// How far in it sits, from 0 to [`MAX_INDENT`].
    pub indent: u8,
    /// Its text, in the runs the dictionary set it in.
    pub runs: Vec<Run<'a>>,
}

impl<'a> Line<'a> {
    fn parsed(line: &'a str) -> Self {
        let mut characters = line.chars();
        let indent = characters
            .next()
            .and_then(|digit| digit.to_digit(10))
            .map_or(0, |digit| digit as u8);
        let runs = characters
            .as_str()
            .split(RUN)
            .filter_map(|run| {
                let mut characters = run.chars();
                let kind = RunKind::marked(characters.next()?);
                Some(Run {
                    kind,
                    text: characters.as_str(),
                })
            })
            .filter(|run| !run.text.is_empty())
            .collect();
        Self { indent, runs }
    }

    /// The line's text, runs joined.
    #[must_use]
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text).collect()
    }
}

/// A stretch of a line in one style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run<'a> {
    /// What the stretch is.
    pub kind: RunKind,
    /// Its text.
    pub text: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(headwords: &str, reading: &str, body: Body) -> String {
        format!("{headwords}{FIELD}{reading}{FIELD}{}", body.into_text())
    }

    #[test]
    fn a_body_reads_back_as_the_lines_and_runs_it_was_written_in() {
        let mut body = Body::new();
        body.line(0);
        body.push(RunKind::Label, "adv.");
        body.push(RunKind::Plain, " very");
        body.line(2);
        body.push(RunKind::Example, "這個問題好回答。");
        let record = record("好", "hao3", body);
        let entry = EntryRef::new(&record);

        let lines: Vec<Line<'_>> = entry.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].indent, 0);
        assert_eq!(
            lines[0].runs,
            [
                Run {
                    kind: RunKind::Label,
                    text: "adv."
                },
                Run {
                    kind: RunKind::Plain,
                    text: " very"
                },
            ]
        );
        assert_eq!(lines[1].indent, 2);
        assert_eq!(lines[1].runs[0].kind, RunKind::Example);
        assert_eq!(entry.reading(), Some("hao3"));
        assert_eq!(entry.headwords().collect::<Vec<_>>(), ["好"]);
    }

    #[test]
    fn a_mark_inside_a_file_is_dropped_rather_than_read() {
        let mut body = Body::new();
        body.push(RunKind::Plain, "a\u{1}9\u{2}lb");
        body.push(RunKind::Emphasis, "\u{7}");
        body.push(RunKind::Plain, "\u{1E}c\u{7}d\te");
        let record = record("字", "", body);
        let lines: Vec<Line<'_>> = EntryRef::new(&record).lines().collect();

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text(), "a9lbcd\te");
        assert_eq!(lines[0].runs.len(), 1);
    }

    #[test]
    fn a_newline_starts_a_line_at_the_same_indent() {
        let mut body = Body::new();
        body.line(0);
        body.push(RunKind::Plain, "sense");
        body.line(1);
        body.push(RunKind::Plain, "first\r\nsecond\n\n");
        let record = record("字", "", body);
        let lines: Vec<Line<'_>> = EntryRef::new(&record).lines().collect();

        assert_eq!(
            lines.iter().map(Line::text).collect::<Vec<_>>(),
            ["sense", "first", "second"]
        );
        assert!(lines[1..].iter().all(|line| line.indent == 1));
    }

    #[test]
    fn an_empty_reading_is_none() {
        let record = record("字", "", Body::new());
        assert_eq!(EntryRef::new(&record).reading(), None);
    }

    #[test]
    fn an_indent_past_the_deepest_is_kept_at_it() {
        let mut body = Body::new();
        body.line(0);
        body.push(RunKind::Plain, "shallow");
        body.line(40);
        body.push(RunKind::Plain, "deep");
        let record = record("字", "", body);
        assert_eq!(
            EntryRef::new(&record)
                .lines()
                .last()
                .map(|line| line.indent),
            Some(MAX_INDENT)
        );
    }

    fn written(body: Body) -> Vec<(u8, String)> {
        EntryRef::new(&record("字", "", body))
            .lines()
            .map(|line| (line.indent, line.text()))
            .collect()
    }

    #[test]
    fn the_shallowest_line_is_drawn_from_the_left_edge() {
        let mut body = Body::new();
        body.line(1);
        body.push(RunKind::Plain, "sense");
        body.line(3);
        body.push(RunKind::Example, "example");
        assert_eq!(
            written(body),
            [(0, "sense".to_owned()), (2, "example".to_owned())]
        );
    }

    #[test]
    fn a_line_of_spaces_alone_is_not_kept() {
        let mut body = Body::new();
        body.line(0);
        body.push(RunKind::Plain, "  ");
        body.line(0);
        body.push(RunKind::Plain, " kept ");
        assert_eq!(written(body), [(0, "kept".to_owned())]);
    }
}
