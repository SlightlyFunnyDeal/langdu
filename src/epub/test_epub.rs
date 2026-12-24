//! Building an EPUB in memory, so a test's fixture is readable in the diff
//! and a ragged case is one more string.

use std::fmt::Write as _;
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const ROOT: &str = "OEBPS";
const PACKAGE: &str = "OEBPS/content.opf";
const NAV: &str = "nav.xhtml";

/// One line of the table of contents being built.
struct NavPoint {
    depth: usize,
    label: String,
    target: String,
}

/// A book under construction.
#[derive(Default)]
pub struct TestBook {
    title: String,
    language: String,
    chapters: Vec<(String, String, bool)>,
    images: Vec<(String, Vec<u8>)>,
    /// The overlays, each the chapter it reads, its own path, and its SMIL.
    overlays: Vec<(String, String, String)>,
    /// The translations, each the chapter it is of, its own path, and its
    /// JSON.
    translations: Vec<(String, String, String)>,
    clips: Vec<(String, Vec<u8>)>,
    navigation: Vec<NavPoint>,
    rightward: bool,
    /// What the reading order opens with that nothing declares.
    promised: Option<String>,
}

impl TestBook {
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            language: "zh-Hant".to_owned(),
            ..Self::default()
        }
    }

    /// A chapter in the reading order, its XHTML given as a body fragment.
    pub fn chapter(mut self, href: &str, body: &str) -> Self {
        self.chapters.push((href.to_owned(), body.to_owned(), true));
        self
    }

    /// A document the book carries but does not count as reading order.
    pub fn aside(mut self, href: &str, body: &str) -> Self {
        self.chapters
            .push((href.to_owned(), body.to_owned(), false));
        self
    }

    pub fn image(mut self, href: &str, bytes: &[u8]) -> Self {
        self.images.push((href.to_owned(), bytes.to_vec()));
        self
    }

    /// An overlay read by the chapter at `chapter`, its SMIL given whole so
    /// that a foreign-shaped one is one more string. Naming one twice is
    /// stating it again rather than carrying two, which is what lets a test
    /// take a narrated book and say its overlay differently.
    pub fn overlay(mut self, chapter: &str, href: &str, smil: &str) -> Self {
        self.overlays.retain(|(_, at, _)| at != href);
        self.overlays
            .push((chapter.to_owned(), href.to_owned(), smil.to_owned()));
        self
    }

    /// A translation of the chapter at `chapter`, its JSON given whole so
    /// that a file of another shape is one more string. Naming one twice
    /// is stating it again rather than carrying two.
    pub fn translation(mut self, chapter: &str, href: &str, json: &str) -> Self {
        self.translations.retain(|(_, at, _)| at != href);
        self.translations
            .push((chapter.to_owned(), href.to_owned(), json.to_owned()));
        self
    }

    /// A clip the archive carries, as whatever bytes read it.
    pub fn clip(mut self, href: &str, bytes: &[u8]) -> Self {
        self.clips.push((href.to_owned(), bytes.to_vec()));
        self
    }

    pub fn navigate(mut self, depth: usize, label: &str, target: &str) -> Self {
        self.navigation.push(NavPoint {
            depth,
            label: label.to_owned(),
            target: target.to_owned(),
        });
        self
    }

    pub const fn rightward(mut self) -> Self {
        self.rightward = true;
        self
    }

    /// Opens the reading order with an entry the manifest does not declare.
    pub fn promising(mut self, id: &str) -> Self {
        self.promised = Some(id.to_owned());
        self
    }

    /// The archive, ready to be read.
    pub fn bytes(&self) -> Vec<u8> {
        self.written(&[])
    }

    /// The same, with the named chapters left out of the archive though the
    /// package still promises them.
    pub fn without(&self, absent: &[&str]) -> Vec<u8> {
        self.written(absent)
    }

    fn written(&self, absent: &[&str]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default();

        zip.start_file("mimetype", stored).expect("the mimetype");
        zip.write_all(b"application/epub+zip").expect("the bytes");

        let mut put = |name: &str, bytes: &[u8]| {
            zip.start_file(name, deflated).expect("an entry");
            zip.write_all(bytes).expect("the bytes");
        };
        put("META-INF/container.xml", container().as_bytes());
        put(PACKAGE, self.package().as_bytes());
        put(&format!("{ROOT}/{NAV}"), self.nav().as_bytes());
        for (href, body, _) in &self.chapters {
            if absent.contains(&href.as_str()) {
                continue;
            }
            put(&format!("{ROOT}/{href}"), chapter_document(body).as_bytes());
        }
        for (href, bytes) in &self.images {
            put(&format!("{ROOT}/{href}"), bytes);
        }
        for (_, href, smil) in &self.overlays {
            put(&format!("{ROOT}/{href}"), smil.as_bytes());
        }
        for (_, href, json) in &self.translations {
            put(&format!("{ROOT}/{href}"), json.as_bytes());
        }
        for (href, bytes) in &self.clips {
            put(&format!("{ROOT}/{href}"), bytes);
        }

        zip.finish().expect("the archive").into_inner()
    }

    fn package(&self) -> String {
        let manifest = self.manifest();
        let mut spine = String::new();
        if let Some(id) = &self.promised {
            let _ = write!(spine, "<itemref idref=\"{id}\"/>");
        }
        for (index, (_, _, linear)) in self.chapters.iter().enumerate() {
            let linear = if *linear { "yes" } else { "no" };
            let _ = write!(spine, "<itemref idref=\"c{index}\" linear=\"{linear}\"/>");
        }
        let direction = if self.rightward { "rtl" } else { "ltr" };

        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" \
             unique-identifier=\"id\">\
             <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
             <dc:identifier id=\"id\">urn:uuid:test</dc:identifier>\
             <dc:title>{}</dc:title><dc:language>{}</dc:language>{refines}\
             </metadata>\
             <manifest><item id=\"nav\" href=\"{NAV}\" \
             media-type=\"application/xhtml+xml\" properties=\"nav\"/>{manifest}</manifest>\
             <spine page-progression-direction=\"{direction}\">{spine}</spine>\
             </package>",
            self.title,
            self.language,
            refines = self.refinements(),
        )
    }

    /// What each chapter says about a translation of its own, which is
    /// how one is reached: a refinement on the chapter's own entry.
    fn refinements(&self) -> String {
        let mut refines = String::new();
        for (index, (href, _, _)) in self.chapters.iter().enumerate() {
            let Some(at) = self
                .translations
                .iter()
                .position(|(chapter, _, _)| chapter == href)
            else {
                continue;
            };
            let _ = write!(
                refines,
                "<meta refines=\"#c{index}\" property=\"langdu:translation\">t{at}</meta>"
            );
        }
        refines
    }

    /// Everything the archive carries, each entry naming what reads it
    /// where a chapter has an overlay.
    fn manifest(&self) -> String {
        let mut manifest = String::new();
        for (index, (href, _, _)) in self.chapters.iter().enumerate() {
            let overlay = self
                .overlays
                .iter()
                .position(|(chapter, _, _)| chapter == href)
                .map(|at| format!(" media-overlay=\"o{at}\""))
                .unwrap_or_default();
            let _ = write!(
                manifest,
                "<item id=\"c{index}\" href=\"{href}\" \
                 media-type=\"application/xhtml+xml\"{overlay}/>"
            );
        }
        for (index, (href, _)) in self.images.iter().enumerate() {
            let _ = write!(
                manifest,
                "<item id=\"i{index}\" href=\"{href}\" media-type=\"image/png\"/>"
            );
        }
        for (index, (_, href, _)) in self.overlays.iter().enumerate() {
            let _ = write!(
                manifest,
                "<item id=\"o{index}\" href=\"{href}\" media-type=\"application/smil+xml\"/>"
            );
        }
        for (index, (href, _)) in self.clips.iter().enumerate() {
            let _ = write!(
                manifest,
                "<item id=\"w{index}\" href=\"{href}\" media-type=\"audio/ogg; codecs=opus\"/>"
            );
        }
        for (index, (_, href, _)) in self.translations.iter().enumerate() {
            let _ = write!(
                manifest,
                "<item id=\"t{index}\" href=\"{href}\" media-type=\"application/json\"/>"
            );
        }
        manifest
    }

    fn nav(&self) -> String {
        let list = nav_list(&self.navigation, 0, &mut 0);
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <html xmlns=\"http://www.w3.org/1999/xhtml\" \
             xmlns:epub=\"http://www.idpf.org/2007/ops\">\
             <head><title>目錄</title></head><body>\
             <nav epub:type=\"toc\"><ol>{list}</ol></nav></body></html>"
        )
    }
}

/// The points at `depth`, each carrying the deeper ones that follow it.
fn nav_list(points: &[NavPoint], depth: usize, next: &mut usize) -> String {
    let mut list = String::new();
    while points.get(*next).is_some_and(|point| point.depth == depth) {
        let point = &points[*next];
        *next += 1;
        let nested = nav_list(points, depth + 1, next);
        let (label, target) = (&point.label, &point.target);
        let _ = write!(list, "<li><a href=\"{target}\">{label}</a>");
        if !nested.is_empty() {
            let _ = write!(list, "<ol>{nested}</ol>");
        }
        list.push_str("</li>");
    }
    list
}

fn container() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <container version=\"1.0\" \
         xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
         <rootfiles><rootfile full-path=\"{PACKAGE}\" \
         media-type=\"application/oebps-package+xml\"/></rootfiles></container>"
    )
}

fn chapter_document(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>章</title></head>\
         <body>{body}</body></html>"
    )
}
