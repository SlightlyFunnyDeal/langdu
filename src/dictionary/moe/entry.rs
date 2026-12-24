//! One row of a ministry sheet as an entry: its readings, then its text
//! line by line, with the ministry's own markers kept.

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::moe::sheet::Row;

/// What sets an example apart inside a sense of the 簡編本.
const EXAMPLE: &str = "[例]";
/// What parts a 成語典 reading from its variant.
const VARIANT: &str = "（變）";
/// The label a 重編本 entry's name in its own language is drawn under.
const ORIGINAL: &str = "原文";

/// One row as an entry, before it is added.
pub struct Entry {
    /// Its headword.
    pub headword: String,
    /// Its reading, empty where it has none: pinyin, or what a layout whose
    /// readings are not pinyin writes.
    pub reading: String,
    /// Its text, laid out.
    pub body: Body,
    /// Which of its headword's readings it is, from 1, as 多音排序 numbers
    /// them; 0 for a word read one way.
    pub order: u8,
}

impl Entry {
    pub(super) fn new(headword: &str, reading: &str, body: Body, order: u8) -> Self {
        Self {
            headword: headword.to_owned(),
            reading: reading.to_owned(),
            body,
            order,
        }
    }
}

/// The columns of the 簡編本 and the 重編本.
pub struct Words {
    headword: usize,
    zhuyin: usize,
    pinyin: usize,
    variant: Option<[usize; 3]>,
    original: Option<usize>,
    variant_character: Option<usize>,
    senses: usize,
    related: Vec<usize>,
    order: Option<usize>,
}

impl Words {
    /// The columns, from `find` for those an entry can do without and
    /// `column` for those it cannot.
    pub fn from_columns(
        find: &dyn Fn(&str) -> Option<usize>,
        column: &dyn Fn(&str) -> Result<usize, Error>,
    ) -> Result<Self, Error> {
        let variant = match (find("變體類型"), find("變體注音"), find("變體漢語拼音"))
        {
            (Some(kind), Some(zhuyin), Some(pinyin)) => Some([kind, zhuyin, pinyin]),
            _ => None,
        };
        Ok(Self {
            headword: column("字詞名")?,
            zhuyin: column("注音一式")?,
            pinyin: column("漢語拼音")?,
            variant,
            original: find("辭條別名"),
            variant_character: find("異體字"),
            senses: column("釋義")?,
            related: ["相似詞", "相反詞", "多音參見訊息"]
                .into_iter()
                .filter_map(find)
                .collect(),
            order: find("多音排序"),
        })
    }

    /// Whether these are the 重編本's, which alone names an entry in its
    /// own language.
    pub const fn is_revised(&self) -> bool {
        self.original.is_some()
    }

    /// `row` as an entry: the pinyin as its reading, then its zhuyin, any
    /// variant reading, its senses one to a line with each example under
    /// its sense, and the words it points to.
    pub fn entry(&self, row: &Row<'_>) -> Entry {
        let mut body = Body::new();
        plain(&mut body, row.get(self.zhuyin));
        if let Some([kind, zhuyin, pinyin]) = self.variant {
            let kind = row.get(kind).trim();
            if !kind.is_empty() {
                let readings = [row.get(zhuyin).trim(), row.get(pinyin).trim()];
                labelled(&mut body, kind, &readings.join("  "));
            }
        }
        if let Some(original) = self.original {
            labelled(&mut body, ORIGINAL, row.get(original));
        }
        let mark = self.variant_character.map(|at| row.get(at).trim());
        if let Some(mark) = mark.filter(|mark| !mark.is_empty()) {
            body.line(0);
            body.push(RunKind::Label, mark);
        }
        for line in lines(row.get(self.senses)) {
            sense(&mut body, line);
        }
        for &column in &self.related {
            body.line(0);
            body.push(RunKind::Reference, row.get(column));
        }
        let order = self.order.and_then(|at| row.get(at).trim().parse().ok());
        Entry::new(
            row.get(self.headword),
            row.get(self.pinyin),
            body,
            order.unwrap_or(0),
        )
    }
}

/// The columns of the 成語典.
pub struct Idioms {
    headword: usize,
    zhuyin: usize,
    pinyin: usize,
    senses: usize,
    usage: [(usize, &'static str); 2],
    examples: usize,
    related: [(usize, &'static str); 2],
}

impl Idioms {
    /// The columns, each of which an entry needs.
    pub fn from_columns(column: &dyn Fn(&str) -> Result<usize, Error>) -> Result<Self, Error> {
        Ok(Self {
            headword: column("成語")?,
            zhuyin: column("注音")?,
            pinyin: column("漢語拼音")?,
            senses: column("釋義")?,
            usage: [
                (column("用法說明-語義說明")?, "語義說明"),
                (column("用法說明-使用類別")?, "使用類別"),
            ],
            examples: column("用法說明-例句")?,
            related: [
                (column("近義成語")?, "近義成語"),
                (column("反義成語")?, "反義成語"),
            ],
        })
    }

    /// `row` as an entry: the reading before any `（變）`, the zhuyin
    /// and the variant after it, the senses, then the usage, examples, and
    /// the idioms near and opposite where it has them. An idiom that points
    /// to another has none of these, so its senses, which say so, are all.
    pub fn entry(&self, row: &Row<'_>) -> Entry {
        let (pinyin, variant_pinyin) = split_variant(row.get(self.pinyin));
        let (zhuyin, variant_zhuyin) = split_variant(row.get(self.zhuyin));
        let mut body = Body::new();
        plain(&mut body, zhuyin);
        if !variant_zhuyin.is_empty() || !variant_pinyin.is_empty() {
            labelled(
                &mut body,
                VARIANT,
                &[variant_zhuyin, variant_pinyin].join("  "),
            );
        }
        plain(&mut body, row.get(self.senses));
        for (column, label) in self.usage {
            labelled(&mut body, label, row.get(column));
        }
        under(&mut body, "例句", RunKind::Example, row.get(self.examples));
        for (column, label) in self.related {
            under(&mut body, label, RunKind::Reference, row.get(column));
        }
        Entry::new(row.get(self.headword), pinyin, body, 0)
    }
}

/// A cell's lines, with their ends' spaces and carriage returns trimmed,
/// and the empty ones left out: what a sense is read from. Elsewhere a cell
/// is pushed whole, and the body breaks its lines.
pub(super) fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
}

/// A reading and the variant after the 成語典's `（變）`, if any.
fn split_variant(text: &str) -> (&str, &str) {
    match text.split_once(VARIANT) {
        Some((reading, variant)) => (reading.trim(), variant.trim()),
        None => (text.trim(), ""),
    }
}

/// A line of the 簡編本's senses: a part of speech alone (`[名]`) as a
/// label, or a sense with each of its `[例]` examples on a line under it.
fn sense(body: &mut Body, line: &str) {
    let is_tag = line.starts_with('[') && line.ends_with(']') && line.matches('[').count() == 1;
    if is_tag {
        body.line(0);
        body.push(RunKind::Label, line);
        return;
    }
    let mut parts = line.split(EXAMPLE);
    plain(body, parts.next().unwrap_or_default());
    for example in parts {
        body.line(1);
        body.push(RunKind::Label, EXAMPLE);
        body.push(RunKind::Example, example);
    }
}

/// `text` on lines of its own, the body breaking it where it breaks.
pub(super) fn plain(body: &mut Body, text: &str) {
    body.line(0);
    body.push(RunKind::Plain, text);
}

/// A line of `text` under `label`, where there is text.
pub(super) fn labelled(body: &mut Body, label: &str, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    body.line(0);
    body.push(RunKind::Label, label);
    body.push(RunKind::Plain, " ");
    body.push(RunKind::Plain, text.trim());
}

/// `label` on a line, and each line of `text` under it as a run of `kind`,
/// where there is text.
pub(super) fn under(body: &mut Body, label: &str, kind: RunKind, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    body.line(0);
    body.push(RunKind::Label, label);
    body.line(1);
    body.push(kind, text);
}
