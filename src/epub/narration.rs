//! Reading a book's own narration back out of it.
//!
//! The inverse of what an export writes: each chapter's media overlay names
//! the sentences of that chapter and the clips that read them, so a book
//! carrying its own audio can fill a reader's cache instead of being spoken
//! again. What is handed over is the sentence as the flattener reads it -
//! the same string the export was asked about, and so the same key.
//!
//! The caller is asked whether it wants a sentence before that sentence's
//! clip is read, which is what keeps opening a book twice from costing its
//! gigabytes twice: a session that already holds the audio reads only the
//! text. One clip is in hand at a time, and nothing here judges what is in
//! it - a clip is bytes to carry, and what makes one usable is known where
//! clips are kept rather than here.
//!
//! What a `<par>` says is followed rather than assumed: the sentence is
//! whichever one the fragment's own byte falls in, so this reads any
//! overlay whose fragments land in the text rather than only the numbering
//! this module writes. A pair it cannot honour is counted rather than
//! guessed at.

use std::collections::HashMap;

use quick_xml::events::Event;
use rbook::Epub;
use rbook::epub::manifest::EpubManifestEntry;
use rbook::epub::spine::EpubSpineEntry;

use crate::epub::resolve::{Resolved, entries_by_href, from_root};
use crate::epub::tags::{ATTRIBUTE_SOURCE, attribute, forgiving, tag_of};

/// One sentence, and the clip a book carries for it.
#[derive(Debug)]
pub struct Narrated {
    /// The sentence as the chapter reads, which is what a cache keys by.
    pub sentence: String,
    /// The clip, as the bytes of whatever file the archive holds.
    pub audio: Vec<u8>,
}

/// What reading a book's narration found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// Sentences handed over with their clips.
    pub paired: usize,
    /// Pairs the file states that this could not honour - a fragment
    /// landing in no text, a clip the archive lacks, or a pair naming part
    /// of a longer recording. A sentence the caller did not want is
    /// neither of these: nothing was asked of the file for it.
    pub skipped: usize,
}

/// Whether a caller wants a sentence, and whether it wants the walk to go
/// on at all.
///
/// The third answer is what lets a walk be interrupted: an archive of
/// gigabytes is handed over a clip at a time but in one call, so stopping
/// between clips is the only way to end it early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// Hand this sentence's clip over.
    Yes,
    /// Pass it over, and carry on.
    No,
    /// Stop before this pair, handing nothing more over.
    Stop,
}

impl From<bool> for Wanted {
    fn from(wanted: bool) -> Self {
        if wanted { Self::Yes } else { Self::No }
    }
}

/// The tags an overlay pairs a sentence and a clip with.
const TAG_PAIR: &str = "par";
const TAG_TEXT: &str = "text";
const TAG_AUDIO: &str = "audio";

/// What a pair states when it names part of a recording rather than the
/// whole of it. Cutting one out would mean decoding the audio, which is
/// what keeping a clip per sentence exists to avoid.
const ATTRIBUTE_BEGINS: &str = "clipBegin";
const ATTRIBUTE_ENDS: &str = "clipEnd";

/// The walk itself, over an archive somebody else opened.
pub(crate) fn walk(
    epub: &Epub,
    mut wants: impl FnMut(&str) -> Wanted,
    mut takes: impl FnMut(Narrated),
) -> Imported {
    let clips = entries_by_href(epub);
    let mut found = Imported::default();

    for spine in epub.spine().iter().filter(EpubSpineEntry::is_linear) {
        let Some((resolved, pairs)) = overlaid(&spine) else {
            continue;
        };
        let document = Overlaid {
            resolved,
            pairs,
            clips: &clips,
        };
        if walk_pairs(document, &mut found, &mut wants, &mut takes) {
            break;
        }
    }

    found
}

/// A document and the overlay reading it, as far as both could be read.
fn overlaid(spine: &EpubSpineEntry<'_>) -> Option<(Resolved, Vec<Option<Pair>>)> {
    let chapter = spine.manifest_entry()?;
    let overlay = chapter.media_overlay()?;
    Some((
        Resolved::of(&chapter.read_str().ok()?),
        pairs(&overlay.read_str().ok()?, overlay.href().as_str()),
    ))
}

/// One document's overlay, ready to be walked.
struct Overlaid<'a> {
    resolved: Resolved,
    pairs: Vec<Option<Pair>>,
    clips: &'a HashMap<String, EpubManifestEntry<'a>>,
}

/// One document's pairs, answering whether it was asked to stop.
fn walk_pairs(
    document: Overlaid<'_>,
    found: &mut Imported,
    mut wants: impl FnMut(&str) -> Wanted,
    mut takes: impl FnMut(Narrated),
) -> bool {
    for stated in document.pairs {
        let Some(pair) = stated else {
            found.skipped += 1;
            continue;
        };
        let Some(sentence) = document.resolved.sentence(&pair.fragment) else {
            found.skipped += 1;
            continue;
        };
        match wants(sentence) {
            Wanted::No => continue,
            Wanted::Stop => return true,
            Wanted::Yes => {}
        }
        let Some(audio) = document.clips.get(pair.audio.as_str()).and_then(read_clip) else {
            found.skipped += 1;
            continue;
        };
        found.paired += 1;
        takes(Narrated {
            sentence: sentence.to_owned(),
            audio,
        });
    }
    false
}

fn read_clip(entry: &EpubManifestEntry<'_>) -> Option<Vec<u8>> {
    entry.read_bytes().ok()
}

/// One `<par>`, as the overlay states it.
struct Pair {
    /// The fragment the `<text>` names, which is what says which sentence.
    fragment: String,
    /// The clip's own path, resolved against the archive's root.
    audio: String,
}

/// The pairs the overlay at `base` states, each `None` where it states one
/// this cannot honour, so that what was passed over is counted rather than
/// silently absent.
fn pairs(smil: &str, base: &str) -> Vec<Option<Pair>> {
    let mut reader = forgiving(smil);
    let mut pairs = Vec::new();
    let (mut fragment, mut audio) = (None, None);

    loop {
        match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(element) | Event::Empty(element)) => {
                match tag_of(element.name().local_name()).as_str() {
                    TAG_PAIR => (fragment, audio) = (None, None),
                    TAG_TEXT => fragment = named(&attribute(&element, ATTRIBUTE_SOURCE)),
                    // A pair naming part of a recording is one this cannot
                    // honour, so it states no clip at all.
                    TAG_AUDIO => {
                        let whole = attribute(&element, ATTRIBUTE_BEGINS).is_empty()
                            && attribute(&element, ATTRIBUTE_ENDS).is_empty();
                        audio = stated(&attribute(&element, ATTRIBUTE_SOURCE))
                            .filter(|_| whole)
                            .map(|src| from_root(base, &src));
                    }
                    _ => {}
                }
            }
            Ok(Event::End(element)) if tag_of(element.name().local_name()) == TAG_PAIR => {
                pairs.push(
                    fragment
                        .take()
                        .zip(audio.take())
                        .map(|(fragment, audio)| Pair { fragment, audio }),
                );
            }
            Ok(_) => {}
        }
    }
    pairs
}

/// The fragment a `src` names, if it names one.
fn named(src: &str) -> Option<String> {
    src.split_once('#')
        .map(|(_, fragment)| fragment.to_owned())
        .filter(|fragment| !fragment.is_empty())
}

/// An attribute's value where it has one, an absent attribute reading as
/// empty rather than as missing.
fn stated(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use crate::epub::archive::Opened;

    use super::Narrated;
    use crate::epub::test_epub::TestBook;

    /// Bytes standing for a clip: nothing here decodes one, so what is
    /// checked is that the bytes say what they are.
    fn wav(mark: u8) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.push(mark);
        bytes
    }

    /// A chapter of two sentences with an overlay reading both.
    fn narrated() -> TestBook {
        TestBook::new("有聲書")
            .chapter(
                "text/ch1.xhtml",
                "<p><span id=\"s1\">第一句。</span><span id=\"s2\">第二句。</span></p>",
            )
            .overlay("text/ch1.xhtml", "overlay/ch1.smil", &smil(&PAIRS))
            .clip("audio/one.opus", &wav(1))
            .clip("audio/two.opus", &wav(2))
    }

    /// What an overlay states, as (fragment, clip, extra attributes).
    const PAIRS: [(&str, &str, &str); 2] = [
        ("s1", "../audio/one.opus", ""),
        ("s2", "../audio/two.opus", ""),
    ];

    fn smil(pairs: &[(&str, &str, &str)]) -> String {
        use std::fmt::Write as _;

        let mut body = String::new();
        for (fragment, audio, extra) in pairs {
            let _ = write!(
                body,
                "<par><text src=\"../text/ch1.xhtml#{fragment}\"/>\
                 <audio src=\"{audio}\"{extra}/></par>"
            );
        }
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <smil xmlns=\"http://www.w3.org/ns/SMIL\" version=\"3.0\"><body>{body}</body></smil>"
        )
    }

    /// Everything the book carries, wanted.
    fn read(book: &TestBook) -> (Vec<Narrated>, usize) {
        wanting(book, |_| true)
    }

    /// The same, where only what `wants` says is asked for.
    fn wanting(book: &TestBook, wants: impl FnMut(&str) -> bool) -> (Vec<Narrated>, usize) {
        let mut heard = Vec::new();
        let found = Opened::read(Cursor::new(book.bytes()))
            .expect("the book opens")
            .narration(wants, |one| heard.push(one));
        assert_eq!(found.paired, heard.len(), "what it counted is what it gave");
        (heard, found.skipped)
    }

    #[test]
    fn a_ragged_chapter_and_a_ragged_overlay_keep_their_pairs() {
        let book = TestBook::new("有聲書")
            .chapter(
                "text/ch1.xhtml",
                "<p><span id=\"s1\">第一句。</i></span><br><span id=\"s2\">第二句。</span></p>",
            )
            .overlay(
                "text/ch1.xhtml",
                "overlay/ch1.smil",
                &smil(&PAIRS).replace("</body>", ""),
            )
            .clip("audio/one.opus", &wav(1))
            .clip("audio/two.opus", &wav(2));

        let (heard, skipped) = read(&book);

        let sentences: Vec<_> = heard.iter().map(|one| one.sentence.as_str()).collect();
        assert_eq!((sentences, skipped), (vec!["第一句。", "第二句。"], 0));
    }

    /// The whole point: each pair comes back as the sentence the chapter
    /// reads and the clip the archive holds for it.
    #[test]
    fn each_pair_comes_back_as_its_sentence_and_its_clip() {
        let (heard, skipped) = read(&narrated());

        assert_eq!(skipped, 0);
        let said: Vec<&str> = heard.iter().map(|one| one.sentence.as_str()).collect();
        assert_eq!(said, ["第一句。", "第二句。"]);
        assert_eq!(heard[0].audio, wav(1));
        assert_eq!(heard[1].audio, wav(2));
    }

    /// A sentence is whichever one the fragment's byte falls in, so an
    /// overlay numbering its own way reads as well as this module's.
    #[test]
    fn a_fragment_names_the_sentence_its_byte_falls_in() {
        let book = TestBook::new("別的號碼")
            .chapter(
                "text/ch1.xhtml",
                "<p>第一句。<span id=\"anything\">第二句。</span></p>",
            )
            .overlay(
                "text/ch1.xhtml",
                "overlay/ch1.smil",
                &smil(&[("anything", "../audio/one.opus", "")]),
            )
            .clip("audio/one.opus", &wav(1));

        let (heard, skipped) = read(&book);

        assert_eq!(skipped, 0);
        assert_eq!(heard[0].sentence, "第二句。");
    }

    /// A pair naming part of a longer recording would need the audio
    /// decoded to cut it out, which keeping a clip per sentence exists to
    /// avoid. It is counted rather than guessed at.
    #[test]
    fn a_pair_naming_part_of_a_recording_is_skipped() {
        let book = narrated().overlay(
            "text/ch1.xhtml",
            "overlay/ch1.smil",
            &smil(&[
                ("s1", "../audio/one.opus", " clipBegin=\"0:00:00.000\""),
                ("s2", "../audio/two.opus", ""),
            ]),
        );

        let (heard, skipped) = read(&book);

        assert_eq!(skipped, 1);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].sentence, "第二句。");
    }

    #[test]
    fn a_fragment_landing_in_no_text_is_skipped() {
        let book = narrated().overlay(
            "text/ch1.xhtml",
            "overlay/ch1.smil",
            &smil(&[("nowhere", "../audio/one.opus", "")]),
        );

        let (heard, skipped) = read(&book);

        assert_eq!((heard.len(), skipped), (0, 1));
    }

    #[test]
    fn a_clip_the_archive_lacks_is_skipped() {
        let book = narrated().overlay(
            "text/ch1.xhtml",
            "overlay/ch1.smil",
            &smil(&[("s1", "../audio/absent.opus", "")]),
        );

        let (heard, skipped) = read(&book);

        assert_eq!((heard.len(), skipped), (0, 1));
    }

    /// A book with no audio in it is not a failure, which is what lets the
    /// reader ask this of every book it opens.
    #[test]
    fn a_book_carrying_no_overlay_pairs_nothing() {
        let book = TestBook::new("無聲").chapter("text/ch1.xhtml", "<p>一句話。</p>");

        let (heard, skipped) = read(&book);

        assert_eq!((heard.len(), skipped), (0, 0));
    }

    /// A sentence nobody wants costs nothing to pass over: its clip is
    /// never read, which is what makes reopening a book whose audio is
    /// already held cost its text rather than its gigabytes.
    #[test]
    fn a_sentence_nobody_wants_is_not_read_at_all() {
        let (heard, skipped) = wanting(&narrated(), |sentence| sentence == "第二句。");

        assert_eq!(skipped, 0, "passing one over is not a pair refused");
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].sentence, "第二句。");
    }
}
