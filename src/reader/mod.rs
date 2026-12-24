//! The reading core: the document model, word segmentation, dictionary
//! lookup, and sentence splitting, shared by every frontend.
//!
//! [`Reader`] is the whole of it: give it CC-CEDICT, and any dictionaries a
//! reader added, and it reads a text into a [`Document`] of sentences and
//! words, each a byte span, and answers what any of those words means in
//! each dictionary that holds it.
//!
//! The module touches no platform: dictionaries arrive as bytes or already
//! built. Finding those files is the frontends' work.
//!
//! Dictionary data is [CC-CEDICT](https://cc-cedict.org/), used under
//! CC BY-SA 4.0. A frontend that ships it carries that attribution.

mod book;
mod document;
mod lookup;
mod parts;
mod pinyin;
mod readings;
mod sandhi;
mod segmenter;
mod sentence;
mod spoken;
mod syllables;
#[cfg(test)]
mod test_fixture;
#[cfg(test)]
mod tests;
mod zhuyin;

pub use book::{Block, BlockKind, Book, Chapter, Image, Link, PageDirection, TocEntry};
pub use document::{Document, Sentence};
pub use lookup::{Found, Reader};
pub use pinyin::{render_pinyin, syllable_tone, tone_of};
pub use sandhi::Run;
pub use sentence::{is_finished, split_sentences};
pub use zhuyin::{is_zhuyin, syllables_in, zhuyin};
