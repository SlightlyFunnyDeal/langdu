//! What something kept between sessions is called.
//!
//! One home for every rule, because each is answered in more than one
//! place - a clip is named where the cache is and again wherever one is
//! deposited from, a book where a bookmark is written and again where one
//! is read - and two spellings of a name are a file written where nothing
//! looks for it.

use crate::reader::Book;

/// Changes to what a cached clip means, so that one from before a change
/// is ignored rather than misread. Raise it when the format or the sound
/// does.
///
/// Two since clips became Opus rather than WAV: a name from before that
/// is never looked for, so what an earlier session wrote is neither read
/// nor mistaken for one of these.
const CLIP_VERSION: u32 = 2;

/// The same for a stored translation. Raise it when the prompt or the
/// answer's shape does.
///
/// Two since a sentence is asked for without the sentences before it, which
/// the earlier prompt let the model translate as well.
const TRANSLATION_VERSION: u32 = 2;

/// What a translation's name starts with: the kind of thing named, so that
/// a translation's version and a clip's count apart.
const TRANSLATION_TAG: &[u8] = b"translation";

/// The same for a remembered place.
const PLACE_VERSION: u32 = 1;

/// How much of a chapter is read to name the book it is in.
///
/// A bounded prefix rather than the whole: naming a book runs before a
/// frontend has anything on screen, and hashing a 3MB novel there is a
/// wait a reader sees. A chapter's length goes into the name beside it,
/// so two chapters agreeing this far apart are still told apart.
const NAMED_BY: usize = 512;

/// What a voice is called: which of a checkpoint's speakers read, and
/// what it was read from, joined. A clip is kept under this, so a book
/// stating the pair names the clips it carries the way the session that
/// made them did.
#[must_use]
pub fn voice_name(speaker: &str, checkpoint: &str) -> String {
    format!("{speaker}\0{checkpoint}")
}

/// What the clip reading `sentence` in `voice` is called.
#[must_use]
pub fn clip_name(voice: &str, sentence: &str) -> u64 {
    fingerprint(&[
        &CLIP_VERSION.to_le_bytes(),
        voice.as_bytes(),
        sentence.as_bytes(),
    ])
}

/// What the English of `sentence` is called, `translator` being whatever
/// answered for it - so a larger model is a different answer rather than
/// a wrong one.
#[must_use]
pub fn translation_name(translator: &str, sentence: &str) -> u64 {
    fingerprint(&[
        TRANSLATION_TAG,
        &TRANSLATION_VERSION.to_le_bytes(),
        translator.as_bytes(),
        sentence.as_bytes(),
    ])
}

/// What to call `chapter` beside its `book`: nothing where the two are called
/// the same, as an article and its one chapter are.
#[must_use]
pub fn chapter_beside<'a>(book: &str, chapter: &'a str) -> &'a str {
    if chapter == book { "" } else { chapter }
}

/// What a book is called: its own text, so the same novel is the same
/// book wherever it was opened from.
#[must_use]
pub fn book_name(book: &Book) -> u64 {
    // Widened rather than left as a `usize`, so a book's name does not
    // depend on the pointer width of the build that named it.
    let lengths: Vec<[u8; 8]> = book
        .chapters
        .iter()
        .map(|chapter| (chapter.text.len() as u64).to_le_bytes())
        .collect();
    let version = PLACE_VERSION.to_le_bytes();
    let mut parts: Vec<&[u8]> = vec![&version, book.title.as_bytes()];
    parts.extend(lengths.iter().map(<[u8; 8]>::as_slice));
    parts.extend(
        book.chapters
            .iter()
            .map(|chapter| opening_of(&chapter.text)),
    );
    fingerprint(&parts)
}

/// The first whole characters of `text`, up to [`NAMED_BY`] bytes.
fn opening_of(text: &str) -> &[u8] {
    let mut end = NAMED_BY.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text.as_bytes()[..end]
}

/// What a name is spelled as, apart from where it is kept, since an
/// export names a clip under the same spelling in an archive of its own.
#[must_use]
pub fn named(name: u64) -> String {
    format!("{name:016x}")
}

/// Names something kept between sessions.
///
/// FNV-1a rather than the standard hasher, whose output is not promised to
/// be the same from one release to the next - and something kept between
/// sessions that is forgotten on a compiler upgrade is not kept. Parts are
/// separated as they are read, so two of them cannot run together into a
/// third name.
#[must_use]
pub fn fingerprint(parts: &[&[u8]]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for byte in parts.iter().flat_map(|part| part.iter().chain(b"\0")) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use crate::reader::{Book, Chapter};

    use super::{NAMED_BY, book_name, clip_name, fingerprint, named, translation_name, voice_name};

    fn book(chapters: &[&str]) -> Book {
        Book {
            title: "書".to_owned(),
            chapters: chapters
                .iter()
                .map(|text| Chapter::from_text((*text).to_owned()))
                .collect(),
            ..Book::default()
        }
    }

    /// A name is what a file is looked for under, so parts are separated
    /// as they are read: two of them running together would be a third
    /// name, and a clip written under it is one nothing finds.
    #[test]
    fn parts_that_run_together_are_still_told_apart() {
        assert_ne!(fingerprint(&[b"ab", b"c"]), fingerprint(&[b"a", b"bc"]));
        assert_ne!(fingerprint(&[b"a"]), fingerprint(&[b"a", b""]));
    }

    /// What a clip sounds like is the words and everything besides them
    /// that decides how they are read, so either changing is a different
    /// clip rather than a wrong one.
    #[test]
    fn a_clip_is_named_by_its_words_and_its_voice() {
        let spoken = clip_name("vivian", "今天好。");

        assert_eq!(spoken, clip_name("vivian", "今天好。"));
        assert_ne!(spoken, clip_name("ethan", "今天好。"));
        assert_ne!(spoken, clip_name("vivian", "你好。"));
    }

    /// The same for a translation, by what answered for it - so a larger
    /// model is a different answer rather than a wrong one.
    #[test]
    fn a_translation_is_named_by_its_words_and_its_translator() {
        let english = translation_name("qwen3-0.6b", "今天好。");

        assert_eq!(english, translation_name("qwen3-0.6b", "今天好。"));
        assert_ne!(english, translation_name("qwen3-1.7b", "今天好。"));
    }

    /// A clip and a translation of one sentence share a directory, so the
    /// two rules must not answer alike for it.
    #[test]
    fn a_clip_and_a_translation_of_one_sentence_are_named_apart() {
        assert_ne!(
            clip_name("x", "今天好。"),
            translation_name("x", "今天好。")
        );
    }

    /// A book is its own text, so the same novel opened from another
    /// folder is the same book and an edited one is not.
    #[test]
    fn a_book_is_named_by_its_own_text() {
        let one = book(&["第一章。", "第二章。"]);

        assert_eq!(book_name(&one), book_name(&book(&["第一章。", "第二章。"])));
        assert_ne!(book_name(&one), book_name(&book(&["第一章。", "另一章。"])));
        assert_ne!(book_name(&one), book_name(&book(&["第一章。"])));
    }

    /// Only a bounded prefix of each chapter is read, so two chapters
    /// agreeing that far apart are told apart by their lengths - which is
    /// what makes naming a novel cheap without making it wrong.
    #[test]
    fn chapters_agreeing_past_the_prefix_are_told_apart_by_length() {
        let opening = "字".repeat(NAMED_BY);
        let short = format!("{opening}一");
        let long = format!("{opening}一二三");

        assert_ne!(book_name(&book(&[&short])), book_name(&book(&[&long])));
    }

    /// The byte layout a book's name is computed from, spelled out.
    ///
    /// What it holds is that the layout is deliberate: the version, the
    /// title, eight bytes of length per chapter, then each opening. That
    /// a 32-bit build agrees is what the widening is for and is not
    /// checkable here, there being no runner on that target - but a
    /// change to the layout that would break it fails this.
    #[test]
    fn a_book_name_is_computed_from_a_stated_layout() {
        let text = "第一章。";
        let version = 1u32.to_le_bytes();
        let length = (text.len() as u64).to_le_bytes();
        let expected = fingerprint(&[&version, "書".as_bytes(), &length, text.as_bytes()]);

        assert_eq!(book_name(&book(&[text])), expected);
    }

    /// The names already written to a reader's disk: a change to the hash,
    /// a separator or a version moves every cached clip and translation
    /// out from under its name, so it must be one made on purpose. The
    /// values were worked out apart from this code.
    #[test]
    fn a_name_kept_on_disk_does_not_move() {
        assert_eq!(fingerprint(&[]), 0xcbf2_9ce4_8422_2325, "FNV-1a's offset");
        assert_eq!(fingerprint(&[b"a"]), 0x089b_e207_b544_f1e4);
        let voice = voice_name("zf_001", "kokoro-v1.1-zh");
        assert_eq!(clip_name(&voice, "今天天氣很好。"), 0xdee4_d7a2_8624_49ab);
        assert_eq!(
            translation_name("qwen3-1.7b", "今天天氣很好。"),
            0x629a_4948_4988_50b6
        );
    }

    /// Sixteen hex digits and nothing else, which is what tells a file
    /// this wrote from one a reader put there of their own.
    #[test]
    fn a_name_is_spelled_as_sixteen_hex_digits() {
        assert_eq!(named(0), "0000000000000000");
        assert_eq!(named(u64::MAX), "ffffffffffffffff");
        assert_eq!(named(0x1234_5678_9abc_def0), "123456789abcdef0");
    }
}
