//! What a fragment of a chapter names, which both readers ask.
//!
//! An overlay and a translation both point at a sentence by the id of the
//! `<span>` it sits in, and neither takes that id's own numbering on
//! trust: the id resolves through the chapter's anchors to a byte, and the
//! sentence is whichever one that byte falls in. So a file numbering its
//! sentences some other way reads as well as one this module wrote.

use std::collections::HashMap;
use std::ops::Range;

use crate::reader::split_sentences;
use rbook::Epub;
use rbook::epub::manifest::EpubManifestEntry;

/// One chapter, flattened and cut into sentences, with the anchors that
/// point into it.
pub(crate) struct Resolved {
    text: String,
    sentences: Vec<Range<usize>>,
    anchors: HashMap<String, usize>,
}

impl Resolved {
    /// Reads one chapter's markup as the text a fragment resolves against.
    pub fn of(xhtml: &str) -> Self {
        let flattened = crate::epub::flatten::flatten(xhtml);
        Self {
            sentences: split_sentences(&flattened.text),
            anchors: flattened.anchors.into_iter().collect(),
            text: flattened.text,
        }
    }

    /// The sentence the anchor `id` stands in, where it stands in one.
    pub fn sentence(&self, id: &str) -> Option<&str> {
        let at = *self.anchors.get(id)?;
        // The spans ascend and do not overlap, so the first ending after
        // the byte is the one holding it.
        let found = self.sentences.partition_point(|span| span.end <= at);
        Some(&self.text[self.sentences.get(found)?.clone()])
    }
}

/// `href`, written in the document at `base`, as named from the archive's
/// root. One that is named from there already, or by a scheme, or that
/// names nothing, stands as it is.
///
/// rbook does the same to a whole document as it reads it, but refuses one
/// that is not well-formed, and a ragged chapter is still to be read.
pub(crate) fn from_root(base: &str, href: &str) -> String {
    let (path, rest) = href.split_at(href.find(['?', '#']).unwrap_or(href.len()));
    if path.is_empty() || path.starts_with('/') || has_scheme(path) {
        return href.to_owned();
    }
    let folder = base.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut steps = Vec::new();
    for step in folder.split('/').chain(path.split('/')) {
        match step {
            "" | "." => {}
            ".." => {
                steps.pop();
            }
            step => steps.push(step),
        }
    }
    format!("/{}{rest}", steps.join("/"))
}

fn has_scheme(path: &str) -> bool {
    path.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && (scheme.chars()).all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    })
}

/// Everything the archive holds, by the name a document reaches it under.
///
/// Gathered once because an audiobook carries one manifest entry per clip
/// and the container's own lookup walks them all: on a novel that is tens
/// of thousands of entries scanned tens of thousands of times.
pub(crate) fn entries_by_href(epub: &Epub) -> HashMap<String, EpubManifestEntry<'_>> {
    epub.manifest()
        .iter()
        .map(|entry| (entry.href().decode().into_owned(), entry))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::from_root;

    #[test]
    fn a_reference_is_named_from_the_archives_root() {
        let named = |href| from_root("/OEBPS/text/ch1.xhtml", href);

        assert_eq!(named("one.png"), "/OEBPS/text/one.png");
        assert_eq!(named("../pictures/./one.png"), "/OEBPS/pictures/one.png");
        assert_eq!(named("../../../one.png"), "/one.png");
        assert_eq!(
            named("圖 一.png#上/../下"),
            "/OEBPS/text/圖 一.png#上/../下"
        );
        assert_eq!(from_root("/ch1.xhtml", "one.png"), "/one.png");
    }

    #[test]
    fn a_reference_that_stands_alone_is_left_as_it_is() {
        for href in [
            "/one.png",
            "https://a.example/b/../c.png",
            "data:,x",
            "",
            "#at",
        ] {
            assert_eq!(from_root("/OEBPS/text/ch1.xhtml", href), href);
        }
    }
}
