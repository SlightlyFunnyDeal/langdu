//! What an export will hold, worked out before any of it is assembled.
//!
//! Pure: it authors the documents, asks the caller for each sentence's
//! audio, and names everything the archive will carry. Keeping it apart
//! from the assembly is what lets the naming and the pairing be tested
//! without a container at all.

use std::collections::HashMap;
use std::time::Duration;

use crate::reader::{Book, Image};

use crate::epub::author::{Spoken, author_chapter};
use crate::epub::export::{Answers, AudioSource, Narration, Written, resource_id, titled};
use crate::epub::overlay::{Paired, author_overlay};

/// Where the chapters, the clips, and the overlays sit in the archive.
const TEXT_DIRECTORY: &str = "text";
const AUDIO_DIRECTORY: &str = "audio";
const OVERLAY_DIRECTORY: &str = "overlay";
const TRANSLATION_DIRECTORY: &str = "translation";
const PICTURE_DIRECTORY: &str = "images";

/// How a chapter reaches what sits beside its own directory, a `src` being
/// read against the document that names it rather than against the
/// package.
const UP: &str = "..";

/// Everything the archive will carry.
pub(crate) struct Plan {
    pub chapters: Vec<PlannedChapter>,
    /// The clips, each once however many sentences point at it - which
    /// is keyed by what the caller named the file, since that is what one
    /// archive entry is, not by the sentence that reached it first.
    pub clips: Vec<PlannedClip>,
    /// The pictures, placed where the export puts them rather than where
    /// the book happened to carry them.
    pub pictures: Vec<PlannedPicture>,
    /// The navigation, as labels and where they point - the container's
    /// own type is the assembly's to name, not this half's.
    pub contents: Vec<PlannedEntry>,
    pub written: Written,
}

/// One line of the navigation.
pub(crate) struct PlannedEntry {
    pub label: String,
    pub href: String,
}

pub(crate) struct PlannedChapter {
    pub id: String,
    pub href: String,
    pub xhtml: String,
    pub overlay: Option<PlannedOverlay>,
    /// The English of whichever of its sentences the caller answered for,
    /// as the file the chapter's own entry points at.
    pub translation: Option<PlannedTranslation>,
    /// Every sentence written into the document, which is what a contents
    /// entry pointing into this chapter resolves against - the numbering
    /// the document itself carries, rather than a second derivation of it.
    pub spoken: Vec<Spoken>,
}

pub(crate) struct PlannedOverlay {
    pub id: String,
    pub href: String,
    pub smil: String,
    pub lasting: Duration,
}

pub(crate) struct PlannedTranslation {
    pub id: String,
    pub href: String,
    pub json: String,
}

pub(crate) struct PlannedClip {
    pub id: String,
    pub href: String,
    pub media_type: String,
    pub audio: AudioSource,
}

pub(crate) struct PlannedPicture {
    pub id: String,
    pub href: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

/// Works out what the export will hold, asking `answers` once per sentence
/// in reading order. `pictures` are the book's, taken from it to be moved.
pub(crate) fn plan_book(book: &Book, pictures: Vec<Image>, mut answers: impl Answers) -> Plan {
    let mut clips = Clips::default();
    let mut chapters = Vec::new();
    let mut written = Written::default();
    let (pictures, placed_pictures) = plan_pictures(pictures);

    for (index, chapter) in book.chapters.iter().enumerate() {
        let authored = author_chapter(
            chapter,
            titled(book),
            book.language.as_deref(),
            &placed_pictures,
        );
        let href = format!("{TEXT_DIRECTORY}/chapter-{:03}.xhtml", index + 1);
        let answered = ask_about(&chapter.text, &authored.spoken, &mut answers, &mut clips);

        written.sentences += authored.spoken.len();
        written.narrated += answered.paired.len();
        written.translated += answered.englished.len();

        chapters.push(PlannedChapter {
            id: format!("chapter{:03}", index + 1),
            overlay: plan_overlay(index, &href, &answered.paired),
            translation: plan_translation(index, &answered.englished),
            href,
            xhtml: authored.xhtml,
            spoken: authored.spoken,
        });
    }

    let contents = contents_of(book, &chapters);
    Plan {
        chapters,
        clips: clips.planned,
        pictures,
        contents,
        written,
    }
}

/// What the caller answered for one chapter: the sentences paired with
/// their clips, and the English of whichever it had any for.
struct Answered {
    paired: Vec<Paired>,
    englished: Vec<(String, String)>,
}

/// Asks `answers` about each of one chapter's sentences, in reading order.
fn ask_about(
    text: &str,
    spoken: &[Spoken],
    answers: &mut impl Answers,
    clips: &mut Clips,
) -> Answered {
    let mut answered = Answered {
        paired: Vec::new(),
        englished: Vec::new(),
    };
    for one in spoken {
        let sentence = &text[one.span.clone()];
        if let Some(clip) = answers.narration(sentence) {
            let duration = clip.duration;
            answered.paired.push(Paired {
                anchor: one.id.clone(),
                audio: clips.place(clip),
                duration,
            });
        }
        if let Some(english) = answers.translation(sentence) {
            answered.englished.push((one.id.clone(), english));
        }
    }
    answered
}

/// Where each picture goes, and how a chapter reaches it from its own
/// directory. A book carries a picture under whatever path it was found
/// at, which says nothing about where this archive should keep it.
fn plan_pictures(images: Vec<Image>) -> (Vec<PlannedPicture>, HashMap<String, String>) {
    let mut planned = Vec::with_capacity(images.len());
    let mut reached = HashMap::with_capacity(images.len());
    let mut taken = HashMap::new();

    for image in images {
        let stem = image
            .href
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("picture");
        let seen: &mut usize = taken.entry(stem.to_owned()).or_default();
        *seen += 1;
        let name = if *seen == 1 {
            stem.to_owned()
        } else {
            format!("{seen}-{stem}")
        };

        let at = format!("{PICTURE_DIRECTORY}/{name}");
        reached.insert(image.href, format!("{UP}/{at}"));
        planned.push(PlannedPicture {
            id: resource_id(&at),
            href: at,
            media_type: image.media_type,
            bytes: image.bytes,
        });
    }
    (planned, reached)
}

/// The clips as they are gathered, and where each one was put.
#[derive(Default)]
struct Clips {
    planned: Vec<PlannedClip>,
    placed: HashMap<String, String>,
}

impl Clips {
    /// Where a clip sits in the archive, placing it the first time its
    /// name is reached. A name is what one entry is, so a name reached
    /// twice is one file pointed at twice.
    fn place(&mut self, narration: Narration) -> String {
        let planned = &mut self.planned;
        self.placed
            .entry(narration.name.clone())
            .or_insert_with(|| {
                let at = format!("{AUDIO_DIRECTORY}/{}", narration.name);
                planned.push(PlannedClip {
                    id: resource_id(&at),
                    href: at.clone(),
                    media_type: narration.media_type,
                    audio: narration.audio,
                });
                at
            })
            .clone()
    }
}

/// A chapter nobody has translated owns no file, the way one nobody has
/// spoken owns no overlay.
fn plan_translation(index: usize, englished: &[(String, String)]) -> Option<PlannedTranslation> {
    if englished.is_empty() {
        return None;
    }
    let at = format!("{TRANSLATION_DIRECTORY}/chapter-{:03}.json", index + 1);
    Some(PlannedTranslation {
        id: resource_id(&at),
        href: at,
        json: crate::epub::sidecar::write(englished),
    })
}

/// A chapter nobody has spoken owns no overlay, rather than an empty one.
fn plan_overlay(index: usize, href: &str, paired: &[Paired]) -> Option<PlannedOverlay> {
    if paired.is_empty() {
        return None;
    }
    let (smil, lasting) = author_overlay(href, paired);
    let at = format!("{OVERLAY_DIRECTORY}/chapter-{:03}.smil", index + 1);
    Some(PlannedOverlay {
        id: resource_id(&at),
        href: at,
        smil,
        lasting,
    })
}

/// The navigation the book carries, or its chapters where it carries none.
///
/// A contents entry points at the sentence its byte falls in, so an entry
/// landing mid-chapter opens there rather than at the chapter's top.
fn contents_of(book: &Book, chapters: &[PlannedChapter]) -> Vec<PlannedEntry> {
    if book.contents.is_empty() {
        return book
            .chapters
            .iter()
            .enumerate()
            .map(|(index, chapter)| PlannedEntry {
                label: chapter
                    .title
                    .clone()
                    .unwrap_or_else(|| chapter_label(index)),
                href: chapters[index].href.clone(),
            })
            .collect();
    }
    book.contents
        .iter()
        .filter_map(|entry| {
            let planned = chapters.get(entry.chapter)?;
            Some(PlannedEntry {
                label: entry.label.clone(),
                href: fragment(planned, entry.offset),
            })
        })
        .collect()
}

/// The chapter's href, with the id of the sentence the offset falls in
/// where it falls in one.
///
/// The sentence is looked up among the ones the document was written with
/// rather than split for a second time, so what an entry points at is by
/// construction a `<span>` the chapter carries.
fn fragment(planned: &PlannedChapter, offset: usize) -> String {
    if offset == 0 {
        return planned.href.clone();
    }
    planned
        .spoken
        .iter()
        .find(|spoken| spoken.span.end > offset)
        .map_or_else(
            || planned.href.clone(),
            |spoken| format!("{}#{}", planned.href, spoken.id),
        )
}

fn chapter_label(index: usize) -> String {
    format!("第 {} 章", index + 1)
}
