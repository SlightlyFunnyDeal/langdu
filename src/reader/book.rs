//! A book: its chapters, the blocks each is built from, its table of
//! contents, and its images.
//!
//! Plain data throughout, assembled by whatever module reads the container
//! and read by the frontends. The fields are public because there is no
//! invariant a constructor could check: that a chapter's blocks tile its
//! text is the flattener's to keep, and comparing them costs as much as
//! building them.

use std::ops::Range;

use crate::reader::sentence::trimmed_span;

/// Which way a book's pages progress, as its spine declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageDirection {
    /// Left to right, which is what a book saying nothing means.
    #[default]
    LeftToRight,
    /// Right to left, which is what a vertically set book declares.
    RightToLeft,
}

/// What one block of a chapter is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Running text.
    Paragraph,
    /// A heading, at the level its tag named, 1 through 6.
    Heading(u8),
    /// Text set apart as a quotation.
    Quote,
    /// A scene break, which holds no text.
    Rule,
    /// A picture, which holds no text.
    Image {
        /// Where the image sits in the book, as the manifest names it.
        href: String,
        /// What the markup says the picture shows.
        alt: String,
    },
}

/// One block: what it is, and where its text sits in the chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// What the block is.
    pub kind: BlockKind,
    /// Its text, as a byte span. Empty for a block that carries none.
    pub span: Range<usize>,
}

impl Block {
    /// A block of running text over the span given.
    #[must_use]
    pub const fn paragraph(span: Range<usize>) -> Self {
        Self {
            kind: BlockKind::Paragraph,
            span,
        }
    }

    /// A picture at the span given, as a test writes one: a book read from a
    /// file has its pictures marked by the flattener.
    #[cfg(test)]
    pub fn image(span: Range<usize>, href: &str, alt: &str) -> Self {
        Self {
            kind: BlockKind::Image {
                href: href.to_owned(),
                alt: alt.to_owned(),
            },
            span,
        }
    }

    /// The layout of a text that arrived with none of its own, such as one
    /// pasted in: each non-blank line becomes a paragraph, trimmed the way
    /// a sentence is.
    #[must_use]
    pub fn lines(text: &str) -> Vec<Self> {
        let mut blocks = Vec::new();
        let mut start = 0;
        for line in text.split('\n') {
            let end = start + line.len();
            blocks.extend(trimmed_span(text, start..end).map(Self::paragraph));
            start = end + 1;
        }
        blocks
    }
}

/// One chapter: a single spine document flattened to one string, with its
/// blocks beside it rather than a tree around it.
#[derive(Debug, Clone)]
pub struct Chapter {
    /// What to call it: its own first heading, else the label the table of
    /// contents gives it, else nothing.
    pub title: Option<String>,
    /// The chapter's text, its blocks joined by newlines.
    pub text: String,
    /// Its blocks, in order.
    pub blocks: Vec<Block>,
}

impl Chapter {
    /// A chapter out of a text that arrived with no layout of its own,
    /// laid out by [`Block::lines`].
    ///
    /// It belongs to no book, so it is called nothing.
    #[must_use]
    pub fn from_text(text: String) -> Self {
        let blocks = Block::lines(&text);
        Self {
            title: None,
            text,
            blocks,
        }
    }
}

/// One line of the table of contents, resolved to a position in the text.
#[derive(Debug, Clone)]
pub struct TocEntry {
    /// What the book calls this place.
    pub label: String,
    /// How deep it is nested, the outermost being zero.
    pub depth: usize,
    /// Which chapter it points into.
    pub chapter: usize,
    /// Where in that chapter's text it points, which is the top of the
    /// chapter unless the entry named a fragment.
    pub offset: usize,
}

/// A picture, carried as the bytes it was stored as.
#[derive(Debug, Clone)]
pub struct Image {
    /// Where it sits in the book, which is what a block naming it says.
    pub href: String,
    /// What the manifest says it is, such as `image/jpeg`.
    pub media_type: String,
    /// The file, unchanged.
    pub bytes: Vec<u8>,
}

/// A link out of a book to a page: what the reader is shown it as, and
/// where it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Its text.
    pub text: String,
    /// The page's address, whole.
    pub url: String,
}

/// A whole book.
#[derive(Debug, Clone, Default)]
pub struct Book {
    /// What the book is called.
    pub title: String,
    /// What language it says it is in, if it says.
    pub language: Option<String>,
    /// Which way its pages progress.
    pub direction: PageDirection,
    /// Its chapters, in reading order.
    pub chapters: Vec<Chapter>,
    /// Its table of contents, flattened, each entry knowing its depth.
    pub contents: Vec<TocEntry>,
    /// Every picture its chapters name.
    pub images: Vec<Image>,
    /// Who published it, where it says: a web article's site.
    pub site: Option<String>,
    /// When it was published, as it says it, where it does.
    pub published: Option<String>,
    /// The pages it links to, in the order it names them: a web article's.
    pub links: Vec<Link>,
}
