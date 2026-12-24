//! Walking an EPUB's spine, table of contents, and pictures into a `Book`.

use std::io::{Read, Seek};

use crate::reader::{BlockKind, Book, Chapter, Image, PageDirection, TocEntry};
use rbook::Epub;
use rbook::ebook::spine::PageDirection as SpineDirection;
use rbook::epub::spine::EpubSpineEntry;

use crate::epub::archive::Opened;
use crate::epub::error::Error;
use crate::epub::flatten::flatten;
use crate::epub::resolve::from_root;

/// What resolving the table of contents needs of a chapter and a reader
/// never does: which manifest entry it was read from, and where its ids fell
/// in the text.
struct Located {
    entry: usize,
    anchors: Vec<(String, usize)>,
}

/// Reads an EPUB into the book model.
///
/// `source` is whatever the caller opened it as - the bytes in a
/// [`Cursor`](std::io::Cursor), or a file it opened itself. Only what the
/// archive is asked for is read, so a book carrying its own narration
/// costs its text rather than its gigabytes.
///
/// # Errors
///
/// [`Error::Container`] if it is not an EPUB, [`Error::Missing`] if the
/// reading order names a document the archive does not hold, and
/// [`Error::Empty`] if the book holds no chapter at all.
pub fn read_book(source: impl Read + Seek + 'static) -> Result<Book, Error> {
    Opened::read(source)?.book()
}

/// The spine, the table of contents, and the pictures, however the archive
/// was reached.
pub(crate) fn walk(epub: &Epub) -> Result<Book, Error> {
    let located = read_chapters(epub)?;
    let contents = read_contents(epub, &located);
    let mut chapters: Vec<Chapter> = located.into_iter().map(|(chapter, _)| chapter).collect();
    let images = read_images(epub, &chapters);
    name_chapters(&mut chapters, &contents);

    Ok(Book {
        title: epub
            .metadata()
            .title()
            .map(|title| title.value().to_owned())
            .unwrap_or_default(),
        language: epub
            .metadata()
            .language()
            .map(|language| language.value().to_owned()),
        direction: match epub.spine().page_direction() {
            SpineDirection::RightToLeft => PageDirection::RightToLeft,
            _ => PageDirection::LeftToRight,
        },
        chapters,
        contents,
        images,
        ..Book::default()
    })
}

/// One chapter per linear spine entry. A book declares its own reading
/// order, so what it marks non-linear - a cover, a note reached by a link -
/// is not part of it.
///
/// A picture's reference is resolved against the archive's own root as the
/// chapter is read, so it is named one way however deep the chapter naming
/// it sits.
///
/// A document that flattens to nothing holds neither text nor picture, which
/// is a page a reader turns past rather than a chapter of the book.
fn read_chapters(epub: &Epub) -> Result<Vec<(Chapter, Located)>, Error> {
    let mut chapters = Vec::new();

    for spine in epub.spine().iter().filter(EpubSpineEntry::is_linear) {
        // An entry the manifest never declares names no document to miss.
        let Some(manifest) = spine.manifest_entry() else {
            continue;
        };
        let xhtml = manifest
            .read_str()
            .map_err(|_| Error::Missing(manifest.href().decode().into_owned()))?;

        let mut flattened = flatten(&xhtml);
        if flattened.blocks.is_empty() {
            continue;
        }
        for block in &mut flattened.blocks {
            if let BlockKind::Image { href, .. } = &mut block.kind {
                *href = from_root(manifest.href().as_str(), href);
            }
        }
        chapters.push((
            Chapter {
                title: None,
                text: flattened.text,
                blocks: flattened.blocks,
            },
            Located {
                entry: manifest.index(),
                anchors: flattened.anchors,
            },
        ));
    }

    if chapters.is_empty() {
        return Err(Error::Empty);
    }
    Ok(chapters)
}

/// The table of contents, each entry resolved to a byte of a chapter's own
/// text. An entry naming a fragment lands where that id stood, which is what
/// lets a book packing several chapters into one file be navigated.
fn read_contents(epub: &Epub, located: &[(Chapter, Located)]) -> Vec<TocEntry> {
    let Some(contents) = epub.toc().contents() else {
        return Vec::new();
    };

    contents
        .flatten()
        .filter_map(|entry| {
            let named = entry.manifest_entry()?.index();
            let chapter = located
                .iter()
                .position(|(_, located)| located.entry == named)?;
            let offset = entry
                .href()
                .and_then(|href| href.fragment())
                .and_then(|id| {
                    located[chapter]
                        .1
                        .anchors
                        .iter()
                        .find_map(|(anchor, at)| (anchor == id).then_some(*at))
                })
                .unwrap_or_default();
            Some(TocEntry {
                label: entry.label().to_owned(),
                depth: entry.depth().saturating_sub(1),
                chapter,
                offset,
            })
        })
        .collect()
}

/// The pictures the chapters name, carried once however many blocks name
/// one. A picture the archive does not hold is dropped rather than refused:
/// its alt text still reads, where a missing chapter is a hole in the book.
fn read_images(epub: &Epub, chapters: &[Chapter]) -> Vec<Image> {
    let mut images: Vec<Image> = Vec::new();

    for chapter in chapters {
        for block in &chapter.blocks {
            let BlockKind::Image { href, .. } = &block.kind else {
                continue;
            };
            if images.iter().any(|image| image.href == *href) {
                continue;
            }
            let Some(entry) = epub.manifest().by_href(href) else {
                continue;
            };
            let Ok(bytes) = entry.read_bytes() else {
                continue;
            };
            images.push(Image {
                href: href.clone(),
                media_type: entry.media_type().to_owned(),
                bytes,
            });
        }
    }

    images
}

/// A chapter is called what its own first heading calls it, since that is
/// what a reader sees on the page; the table of contents names the ones that
/// open without one.
fn name_chapters(chapters: &mut [Chapter], contents: &[TocEntry]) {
    for (index, chapter) in chapters.iter_mut().enumerate() {
        let heading = chapter
            .blocks
            .iter()
            .find(|block| matches!(block.kind, BlockKind::Heading(_)))
            .map(|block| chapter.text[block.span.clone()].to_owned());
        chapter.title = heading.or_else(|| {
            contents
                .iter()
                .find(|entry| entry.chapter == index && entry.offset == 0)
                .map(|entry| entry.label.clone())
        });
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use crate::reader::{BlockKind, Book, Image, PageDirection};

    use super::read_book;
    use crate::epub::error::Error;
    use crate::epub::test_epub::TestBook;

    const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n not really a picture";

    fn novel() -> TestBook {
        TestBook::new("傾城之戀")
            .chapter(
                "text/ch1.xhtml",
                "<h1>第一章</h1><p>今天天氣很好。</p>\
                 <p id=\"middle\">你好世界。</p>",
            )
            .chapter(
                "text/ch2.xhtml",
                "<p>沒有標題的一章。</p><img src=\"../pictures/one.png\" alt=\"畫\"/>",
            )
            .image("pictures/one.png", PICTURE)
            .navigate(0, "第一章", "text/ch1.xhtml")
            .navigate(1, "中間", "text/ch1.xhtml#middle")
            .navigate(0, "第二章", "text/ch2.xhtml")
    }

    fn picture_of<'a>(book: &'a Book, href: &str) -> Option<&'a Image> {
        book.images.iter().find(|image| image.href == href)
    }

    #[test]
    fn a_book_reads_into_its_chapters_in_reading_order() {
        let book = read_book(Cursor::new(novel().bytes())).expect("the book reads");

        assert_eq!(book.title, "傾城之戀");
        assert_eq!(book.language.as_deref(), Some("zh-Hant"));
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.chapters[0].text, "第一章\n今天天氣很好。\n你好世界。");
        assert_eq!(book.chapters[1].text, "沒有標題的一章。");
    }

    /// The heading is what a reader sees on the page; the outline names the
    /// chapters that open without one.
    #[test]
    fn a_chapter_is_called_what_its_heading_calls_it() {
        let book = read_book(Cursor::new(novel().bytes())).expect("the book reads");

        assert_eq!(book.chapters[0].title.as_deref(), Some("第一章"));
        assert_eq!(book.chapters[1].title.as_deref(), Some("第二章"));
    }

    /// The book the design was checked against packs a whole novel into one
    /// spine file, so an entry naming a fragment has to land where that id
    /// stood rather than at the top of the file.
    #[test]
    fn a_contents_entry_naming_a_fragment_lands_where_that_id_stood() {
        let book = read_book(Cursor::new(novel().bytes())).expect("the book reads");

        let labels: Vec<&str> = book
            .contents
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(labels, ["第一章", "中間", "第二章"]);

        let middle = &book.contents[1];
        assert_eq!((middle.chapter, middle.depth), (0, 1));
        assert_eq!(&book.chapters[0].text[middle.offset..], "你好世界。");
        assert_eq!(book.contents[0].offset, 0);
    }

    /// The shape a converted book actually has: a whole chapter in one
    /// element, its contents entries pointing at ids inside it. Resolving
    /// those to the block would land every one of them on the first word.
    #[test]
    fn a_contents_entry_inside_a_block_lands_on_its_own_sentence() {
        let bytes = TestBook::new("一段")
            .chapter(
                "text/all.xhtml",
                "<div><p>第一句。<span id=\"two\">第二句。</span>\
                 <span id=\"three\">第三句。</span></p></div>",
            )
            .navigate(0, "第二句", "text/all.xhtml#two")
            .navigate(0, "第三句", "text/all.xhtml#three")
            .bytes();

        let book = read_book(Cursor::new(bytes)).expect("the book reads");

        let text = &book.chapters[0].text;
        assert_eq!(text, "第一句。第二句。第三句。");
        let places: Vec<&str> = book
            .contents
            .iter()
            .map(|entry| &text[entry.offset..])
            .collect();
        assert_eq!(places, ["第二句。第三句。", "第三句。"]);
    }

    #[test]
    fn a_document_the_book_leaves_out_of_its_reading_order_is_not_a_chapter() {
        let bytes = novel().aside("text/note.xhtml", "<p>附註。</p>").bytes();

        let book = read_book(Cursor::new(bytes)).expect("the book reads");

        assert_eq!(book.chapters.len(), 2, "the aside became a chapter");
    }

    /// A block names its picture the way the markup did, relative to the
    /// chapter's own place in the archive. Every reference is resolved to
    /// the archive's root as the chapter is read, so one name answers for a
    /// picture and the block carries that name.
    #[test]
    fn a_picture_is_carried_as_its_bytes_under_one_name() {
        let book = read_book(Cursor::new(novel().bytes())).expect("the book reads");

        let BlockKind::Image { href, alt } = &book.chapters[1].blocks[1].kind else {
            panic!("the picture is not a block: {:?}", book.chapters[1].blocks);
        };
        assert_eq!(alt, "畫");
        assert_eq!(href, "/OEBPS/pictures/one.png");
        let image = picture_of(&book, href).expect("the picture is held");
        assert_eq!(image.bytes, PICTURE);
        assert_eq!(image.media_type, "image/png");
    }

    /// Two chapters at different depths naming one picture must name it
    /// alike, which is what resolving against the archive's root buys.
    #[test]
    fn chapters_at_different_depths_name_one_picture_alike() {
        let bytes = novel()
            .chapter(
                "shallow.xhtml",
                "<img src=\"pictures/one.png\" alt=\"淺\"/><p>淺處。</p>",
            )
            .bytes();

        let book = read_book(Cursor::new(bytes)).expect("the book reads");

        assert_eq!(book.images.len(), 1, "one picture was carried twice");
    }

    #[test]
    fn a_rightward_spine_is_kept() {
        let book = read_book(Cursor::new(novel().rightward().bytes())).expect("the book reads");

        assert_eq!(book.direction, PageDirection::RightToLeft);
    }

    #[test]
    fn a_leftward_spine_is_the_default() {
        let book = read_book(Cursor::new(novel().bytes())).expect("the book reads");

        assert_eq!(book.direction, PageDirection::LeftToRight);
    }

    #[test]
    fn what_is_not_an_epub_is_refused() {
        let error = read_book(Cursor::new(b"not a book at all".to_vec())).expect_err("refused");

        assert!(matches!(error, Error::Container(_)), "{error:?}");
    }

    /// The text is the point of the file, so a reading order promising a
    /// document the archive lacks is a broken book rather than a ragged one.
    #[test]
    fn a_reading_order_promising_a_document_the_archive_lacks_is_refused() {
        let bytes = novel().without(&["text/ch2.xhtml"]);

        let error = read_book(Cursor::new(bytes)).expect_err("refused");

        assert!(matches!(error, Error::Missing(_)), "{error:?}");
    }

    /// A converted book is ragged, and a chapter's markup is read as far as
    /// it can be made out rather than costing the whole book.
    #[test]
    fn a_ragged_chapter_is_read_to_its_end_with_its_pictures() {
        let bytes = novel()
            .chapter(
                "text/ch3.xhtml",
                "<p>風<b>和</i>雨。<br>雷 & 電。</p></p></div></div></div>\
                 <img src=\"../pictures/one.png\" alt=\"畫\"><p>後天放晴。</p>",
            )
            .bytes();

        let book = read_book(Cursor::new(bytes)).expect("the book reads");

        let ragged = &book.chapters[2];
        assert_eq!(ragged.text, "風和雨。\n雷 & 電。\n後天放晴。");
        let named = (ragged.blocks.iter()).find_map(|block| match &block.kind {
            BlockKind::Image { href, .. } => Some(href.as_str()),
            _ => None,
        });
        assert_eq!(named, Some("/OEBPS/pictures/one.png"));
        assert_eq!(book.chapters[1].text, "沒有標題的一章。");
    }

    #[test]
    fn a_reading_order_naming_what_the_book_never_declares_passes_it_over() {
        let bytes = novel().promising("cover").bytes();

        let book = read_book(Cursor::new(bytes)).expect("the book reads");

        assert_eq!(book.chapters.len(), 2);
    }

    #[test]
    fn a_book_with_nothing_to_read_is_refused() {
        let bytes = TestBook::new("空").chapter("empty.xhtml", "").bytes();

        assert!(matches!(read_book(Cursor::new(bytes)), Err(Error::Empty)));
    }
}
