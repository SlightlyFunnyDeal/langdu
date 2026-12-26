//! Writing a book back out as an EPUB 3, with its audio and its English.
//!
//! The text is whole; both the rest are whatever the caller answers for,
//! so a book read halfway exports as a book read halfway rather than as a
//! failure. A sentence with no clip is absent from the overlay, which is
//! what a reader treats as a passage to read for oneself, and one with no
//! English is absent from its chapter's translation.
//!
//! The module still opens nothing of its own: a clip arrives as bytes or as
//! a path the caller located, and the archive is written into whatever the
//! caller opened. A path is handed to the container as a path, so a whole
//! book's audio is never resident at once.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;
use web_time::{SystemTime, UNIX_EPOCH};

use crate::reader::{Book, PageDirection};

use crate::epub::error::Error;
use crate::epub::overlay::clock;
use crate::epub::plan::{
    Plan, PlannedChapter, PlannedClip, PlannedOverlay, PlannedPicture, PlannedTranslation,
    plan_book,
};

/// Where one sentence's audio comes from.
#[derive(Debug)]
pub enum AudioSource {
    /// The clip, in hand.
    Memory(Vec<u8>),
    /// A file holding the clip, read as the archive is written.
    File(PathBuf),
}

/// One sentence's audio, and what it is called in the archive.
#[derive(Debug)]
pub struct Narration {
    /// What the clip's file is called in the archive, extension and all.
    /// Stable per sentence, so a sentence occurring twice is carried once
    /// and pointed at twice.
    pub name: String,
    /// What kind of audio it is, which the archive has to state and this
    /// module cannot know: a clip arrives as bytes nothing here reads, so
    /// what they are is the caller's to say. EPUB names three types as
    /// core, and a book carrying one of those is a book every reader is
    /// obliged to play.
    pub media_type: String,
    /// Where the clip comes from.
    pub audio: AudioSource,
    /// How long it sounds for, which the overlay metadata states.
    ///
    /// The caller's to say because the archive is written in one pass:
    /// the metadata naming what a clip lasts is laid down before the clip
    /// itself is copied through, so nothing here can go back and read a
    /// header afterwards.
    pub duration: Duration,
}

/// What an export asks of its caller, once per sentence in reading order.
///
/// A trait rather than two closures because both answers come from the
/// same place - the caches a reader holds - and two closures would each
/// want it mutably. A caller with only audio to give is a closure, which
/// the blanket implementation below is for.
pub trait Answers {
    /// The clip that reads `sentence`, where the caller has one.
    fn narration(&mut self, sentence: &str) -> Option<Narration>;

    /// What `sentence` says in English, where the caller has it.
    fn translation(&mut self, sentence: &str) -> Option<String> {
        let _ = sentence;
        None
    }
}

impl<F: FnMut(&str) -> Option<Narration>> Answers for F {
    fn narration(&mut self, sentence: &str) -> Option<Narration> {
        self(sentence)
    }
}

/// Who read the book, for the metadata that records it.
#[derive(Debug, Clone)]
pub struct Narrator {
    /// Which of the checkpoint's voices read.
    pub speaker: String,
    /// What it was read from, so two exports of one book are
    /// distinguishable by what made them.
    pub checkpoint: String,
}

/// What made this book what it is, as the metadata records it.
#[derive(Debug, Clone)]
pub struct Credits {
    /// What read it aloud.
    pub narrator: Narrator,
    /// What turned it into English, where anything did.
    ///
    /// Recorded for a reader to see rather than acted on: a translation
    /// read back out lands under the session's own translator, the way a
    /// clip lands under its own voice whatever the book says read it.
    pub translator: Option<String>,
}

/// What an export carried.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// Sentences in the book.
    pub sentences: usize,
    /// How many of them the caller gave a clip for.
    pub narrated: usize,
    /// How many of them the caller gave an English rendering for.
    pub translated: usize,
}

/// Writes `book` as an EPUB 3, pairing each sentence `answers` answers for
/// with the clip that reads it and the English of it.
///
/// `answers` is asked once per sentence, in reading order; answering
/// `None` leaves that sentence out of the overlay, or out of the
/// translation its chapter carries, and changes nothing else.
///
/// The book is taken rather than borrowed, so that its pictures are moved
/// into the archive rather than copied beside it.
///
/// # Errors
///
/// Returns [`Error::Container`] if the archive cannot be assembled or
/// written, which includes the caller's own writer failing and a clip file
/// that cannot be read.
pub fn write_book(
    mut book: Book,
    credits: &Credits,
    answers: impl Answers,
    into: impl Write,
) -> Result<Written, Error> {
    let pictures = std::mem::take(&mut book.images);
    let plan = plan_book(&book, pictures, answers);
    let written = plan.written;
    assemble(plan, &book, credits)
        .write()
        .target(rbook::epub::metadata::EpubVersion::EPUB3)
        .compression(STORED)
        .write(into)
        .map_err(|why| Error::Container(why.to_string()))?;
    Ok(written)
}

/// Turns the plan into the archive, which is where `rbook` is reached and
/// the only place this module names its types.
///
/// The plan is consumed rather than read, so that a book's documents are
/// moved into the archive rather than copied beside it.
fn assemble(plan: Plan, book: &Book, credits: &Credits) -> rbook::epub::Epub {
    use rbook::ebook::toc::TocEntryKind;
    use rbook::epub::metadata::EpubVersion;
    use rbook::epub::spine::DetachedEpubSpineEntry as Spine;
    use rbook::epub::toc::DetachedEpubTocEntry as TocEntry;

    let lasting = plan
        .chapters
        .iter()
        .filter_map(|chapter| chapter.overlay.as_ref())
        .map(|overlay| overlay.lasting)
        .sum();
    // A book nothing translated says nothing about what would have.
    let translator = credits
        .translator
        .as_deref()
        .filter(|_| plan.written.translated > 0);
    let mut editor = opening(book, &credits.narrator, translator, lasting);
    for clip in plan.clips {
        editor = editor.resource(clip_entry(clip));
    }
    for picture in plan.pictures {
        editor = editor.resource(picture_entry(picture));
    }

    let (editor, order) = place_chapters(editor, plan.chapters);

    let contents = plan
        .contents
        .into_iter()
        .map(|entry| TocEntry::new(entry.label).href(entry.href))
        .collect::<Vec<_>>();

    let mut epub = editor.build();
    // What the checkpoint is recorded under is a word of our own, and a
    // word of one's own has to say where it comes from.
    epub.package_mut()
        .prefixes_mut()
        .insert((VOCABULARY_PREFIX, VOCABULARY));
    for id in order {
        epub.spine_mut().push(Spine::new(id));
    }
    // Inserting the root replaces the label the editor was opened with,
    // so it is given again: an empty one is a file headed by nothing.
    epub.toc_mut().insert_root(
        TocEntryKind::Toc,
        EpubVersion::EPUB3,
        TocEntry::new(titled(book).to_owned()).children(contents),
    );
    epub
}

/// Every chapter, each with whatever it reaches - its overlay, its
/// translation - placed before it, and the reading order they make.
fn place_chapters(
    mut editor: rbook::epub::EpubEditor<'_>,
    chapters: Vec<PlannedChapter>,
) -> (rbook::epub::EpubEditor<'_>, Vec<String>) {
    let mut order = Vec::with_capacity(chapters.len());
    for mut chapter in chapters {
        order.push(chapter.id.clone());
        let mut named = None;
        if let Some(overlay) = chapter.overlay.take() {
            editor = editor.resource(overlay_entry(&overlay));
            named = Some(overlay.id);
        }
        let mut englished = None;
        if let Some(translation) = chapter.translation.take() {
            englished = Some(translation.id.clone());
            editor = editor.resource(translation_entry(translation));
        }
        editor = editor.resource(chapter_entry(chapter, named, englished));
    }
    (editor, order)
}

/// The book itself: what it is called, what names it, which way it is set,
/// and what read it.
fn opening<'a>(
    book: &Book,
    narrator: &Narrator,
    translator: Option<&str>,
    lasting: Duration,
) -> rbook::epub::EpubEditor<'a> {
    use rbook::ebook::metadata::datetime::DateTime;
    use rbook::epub::Epub;
    use rbook::epub::metadata::{DetachedEpubMetaEntry as Meta, EpubVersion};

    // Given, since rbook has no clock in a page and leaves out what an EPUB
    // must say.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let editor = Epub::builder()
        .version(EpubVersion::EPUB3)
        .modified_date(DateTime::from_unix(now.as_secs() as i64))
        .identifier(identifier(book))
        .title(titled(book))
        .toc_title(titled(book).to_owned())
        .language(book.language.as_deref().unwrap_or(UNDETERMINED_LANGUAGE))
        .page_direction(page_direction(book.direction))
        .meta(Meta::meta(NARRATOR_PROPERTY).value(narrator.speaker.clone()))
        .meta(Meta::meta(CHECKPOINT_PROPERTY).value(narrator.checkpoint.clone()))
        .meta(Meta::meta(DURATION_PROPERTY).value(clock(lasting)));
    match translator {
        Some(translator) => {
            editor.meta(Meta::meta(TRANSLATOR_PROPERTY).value(translator.to_owned()))
        }
        None => editor,
    }
}

/// What a book is called in the file, which is never nothing: a title is
/// required and an empty one is a book a reader may refuse, where a text
/// pasted in has none to give.
pub(crate) fn titled(book: &Book) -> &str {
    if book.title.trim().is_empty() {
        UNTITLED
    } else {
        &book.title
    }
}

fn clip_entry(clip: PlannedClip) -> rbook::epub::manifest::DetachedEpubManifestEntry {
    use rbook::ebook::resource::ResourceContent;
    use rbook::epub::manifest::DetachedEpubManifestEntry as Entry;

    Entry::new(clip.id)
        .href(clip.href)
        .media_type(clip.media_type)
        .content(match clip.audio {
            AudioSource::Memory(bytes) => ResourceContent::from(bytes),
            AudioSource::File(path) => ResourceContent::from(path),
        })
}

fn picture_entry(picture: PlannedPicture) -> rbook::epub::manifest::DetachedEpubManifestEntry {
    rbook::epub::manifest::DetachedEpubManifestEntry::new(picture.id)
        .href(picture.href)
        .media_type(picture.media_type)
        .content(picture.bytes)
}

/// An overlay states what it lasts as a refinement of its own entry, which
/// is where a reader looks for it.
fn overlay_entry(overlay: &PlannedOverlay) -> rbook::epub::manifest::DetachedEpubManifestEntry {
    use rbook::epub::manifest::DetachedEpubManifestEntry as Entry;
    use rbook::epub::metadata::DetachedEpubMetaEntry as Meta;

    Entry::new(overlay.id.clone())
        .href(overlay.href.clone())
        .media_type(SMIL_MEDIA_TYPE)
        .content(overlay.smil.clone())
        .refinement(Meta::meta(DURATION_PROPERTY).value(clock(overlay.lasting)))
}

/// A chapter's translation is a resource of its own, which the chapter
/// reaches through a refinement the way it reaches its overlay through an
/// attribute the format already has a word for.
fn translation_entry(
    translation: PlannedTranslation,
) -> rbook::epub::manifest::DetachedEpubManifestEntry {
    rbook::epub::manifest::DetachedEpubManifestEntry::new(translation.id)
        .href(translation.href)
        .media_type(JSON_MEDIA_TYPE)
        .content(translation.json)
}

fn chapter_entry(
    chapter: PlannedChapter,
    overlay: Option<String>,
    translation: Option<String>,
) -> rbook::epub::manifest::DetachedEpubManifestEntry {
    use rbook::epub::manifest::DetachedEpubManifestEntry as Entry;
    use rbook::epub::metadata::DetachedEpubMetaEntry as Meta;

    let entry = Entry::new(chapter.id)
        .href(chapter.href)
        .media_type(XHTML_MEDIA_TYPE)
        .content(chapter.xhtml);
    let entry = match overlay {
        Some(overlay) => entry.media_overlay(overlay),
        None => entry,
    };
    match translation {
        Some(named) => entry.refinement(Meta::meta(TRANSLATION_PROPERTY).value(named)),
        None => entry,
    }
}

const fn page_direction(direction: PageDirection) -> rbook::ebook::spine::PageDirection {
    match direction {
        PageDirection::LeftToRight => rbook::ebook::spine::PageDirection::LeftToRight,
        PageDirection::RightToLeft => rbook::ebook::spine::PageDirection::RightToLeft,
    }
}

/// What names this book, which every EPUB must carry one of.
///
/// Derived from the book's own text rather than drawn at random, so that
/// exporting one book twice names it the same thing both times - and with
/// a hash of this module's own, the standard hasher's output not being
/// promised to be the same from one release to the next.
fn identifier(book: &Book) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET;
    let texts = book.chapters.iter().map(|chapter| chapter.text.as_str());
    for byte in std::iter::once(book.title.as_str())
        .chain(texts)
        .flat_map(|part| part.as_bytes().iter().chain(b"\0"))
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("urn:langdu:{hash:016x}")
}

/// A manifest id out of an href, which has to be a name rather than a path.
pub(crate) fn resource_id(href: &str) -> String {
    let mut id = String::with_capacity(href.len() + 1);
    id.push('r');
    for character in href.chars() {
        id.push(if character.is_ascii_alphanumeric() {
            character
        } else {
            '_'
        });
    }
    id
}

const XHTML_MEDIA_TYPE: &str = "application/xhtml+xml";
const SMIL_MEDIA_TYPE: &str = "application/smil+xml";
const JSON_MEDIA_TYPE: &str = "application/json";

/// Audio does not deflate, and the text that would shrink is kilobytes in
/// an archive of gigabytes, so nothing in it is compressed.
const STORED: u8 = 0;

/// What a book with nothing to call itself is called. Required, like the
/// language below: a reader is obliged to open a book that states both.
const UNTITLED: &str = "未命名";

/// What a book that does not say what language it is in is written as.
/// The tag for exactly that, since stating nothing is not allowed and
/// guessing at the text is not this module's to do - what language a book
/// is in is known where the book is made.
const UNDETERMINED_LANGUAGE: &str = "und";

/// Where the one word of our own in the metadata comes from. Not a
/// resolvable address - this project has no home to point at - but an
/// identifier of the same shape as the one a book is named by.
const VOCABULARY_PREFIX: &str = "langdu";
const VOCABULARY: &str = "urn:langdu:vocabulary#";

const DURATION_PROPERTY: &str = "media:duration";
const NARRATOR_PROPERTY: &str = "media:narrator";
const CHECKPOINT_PROPERTY: &str = "langdu:checkpoint";
const TRANSLATOR_PROPERTY: &str = "langdu:translator";

/// What a chapter names its own translation under. A word of our own,
/// where the audio's is the format's; the shape is the same.
pub(crate) const TRANSLATION_PROPERTY: &str = "langdu:translation";
