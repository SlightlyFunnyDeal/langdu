//! An article's pictures, fetched once its text is found and put into its
//! copy, each in place of its address.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use dom_query::{Document, NodeRef};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat};
use url::Url;
use web_time::Instant;

use super::links::{LINKS, base_of, elsewhere};
use super::pictures::{IMAGES, SHORT_SIDE, format_of};
use super::web::Web;
use super::{Page, is_url, read_kept};

/// How long an article waits for its pictures, all of them together, and the
/// most bytes they are read for.
const PATIENCE: Duration = Duration::from_secs(5);
const MOST: u32 = 10 * 1024 * 1024;

/// The longest side a picture is kept at, a book's once decoded and an
/// article's in its copy: far more than any page draws it at, and a bound on
/// what a camera's photograph costs.
pub const LONGEST_KEPT: u32 = 1024;

/// The bytes past which a picture is written again, as a JPEG of this
/// quality: a browser holds every copy in memory from its start.
const HEAVY: usize = 300 * 1024;
const QUALITY: u8 = 80;

/// What a picture's own address ends in, where a link goes to the picture.
const PICTURE_ENDS: [&str; 6] = [".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg"];

impl Web {
    /// `page`, the article at `url`, with those of its pictures that come in
    /// time; without them where none does.
    pub async fn pictured(&self, page: Page, url: &str) -> Page {
        let started = Instant::now();
        let mut left = MOST;
        let mut come = HashMap::new();
        for address in addresses(&page.html, url) {
            let patience = PATIENCE.saturating_sub(started.elapsed());
            if patience.is_zero() || left == 0 {
                break;
            }
            let Ok((bytes, _)) = self.within(&address, patience, left).await else {
                continue;
            };
            left = left.saturating_sub(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
            if let Some(carried) = carried_as(bytes) {
                come.insert(address, carried);
            }
        }
        if come.is_empty() {
            return page;
        }
        let html = carrying(&page.html, url, come);
        match read_kept(&html) {
            Ok(book) => Page { book, html },
            Err(_) => page,
        }
    }
}

/// The addresses of the pictures in `html`, the copy of the article at `url`,
/// each once and in the order they stand.
fn addresses(html: &str, url: &str) -> Vec<String> {
    let document = Document::from(html);
    let base = base_of(url);
    let mut seen = HashSet::new();
    (document.select_matcher(&IMAGES).nodes().iter())
        .filter_map(|picture| address_of(picture, base.as_ref()))
        .filter(|address| seen.insert(address.clone()))
        .collect()
}

/// `html` with each picture that has `come` in place of its address, where it
/// first stands.
fn carrying(html: &str, url: &str, mut come: HashMap<String, String>) -> String {
    let document = Document::from(html);
    let base = base_of(url);
    for picture in document.select_matcher(&IMAGES).nodes() {
        let address = address_of(picture, base.as_ref());
        if let Some(carried) = address.and_then(|address| come.remove(&address)) {
            picture.set_attr("src", &carried);
            picture.remove_attr("srcset");
        }
    }
    document.html().to_string()
}

/// Where `picture` is, read against `base`, unless it stands for
/// another story: in a link to a page, and not to the picture itself.
fn address_of(picture: &NodeRef, base: Option<&Url>) -> Option<String> {
    let is_to_a_story = |above: &NodeRef| {
        above.is_match(&LINKS) && elsewhere(above, base).is_some_and(|url| !is_picture(&url))
    };
    if picture
        .ancestors_it(None)
        .any(|above| is_to_a_story(&above))
    {
        return None;
    }
    let source = picture
        .attr("src")
        .filter(|source| !source.trim().is_empty())?;
    let address = Url::options().base_url(base).parse(source.trim()).ok()?;
    is_url(address.as_str()).then(|| address.to_string())
}

fn is_picture(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    PICTURE_ENDS.iter().any(|end| path.ends_with(end))
}

/// The address `bytes` are carried as, if they are a picture of the article's
/// own that can be drawn: written again where that makes them smaller.
fn carried_as(bytes: Vec<u8>) -> Option<String> {
    let format = format_of(&bytes)?;
    let picture = image::load_from_memory_with_format(&bytes, format).ok()?;
    let small = shrunk(&picture);
    let again = (small.is_some() || bytes.len() > HEAVY)
        .then(|| written_again(small.as_ref().unwrap_or(&picture)))
        .flatten()
        .filter(|(_, again)| again.len() < bytes.len());
    let (format, bytes) = again.unwrap_or((format, bytes));
    let media_type = format.to_mime_type();
    Some(format!(
        "data:{media_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

/// `picture` with its long side at [`LONGEST_KEPT`], if it is longer; a strip
/// longer still, so that its short side is an article's picture's yet.
fn shrunk(picture: &DynamicImage) -> Option<DynamicImage> {
    let (long, short) = (
        picture.width().max(picture.height()),
        picture.width().min(picture.height()),
    );
    let longest = LONGEST_KEPT.max((long * SHORT_SIDE.start()).div_ceil(short));
    (long > longest).then(|| picture.thumbnail(longest, longest))
}

/// `picture` as a JPEG, or as a PNG where it is clear in places.
fn written_again(picture: &DynamicImage) -> Option<(ImageFormat, Vec<u8>)> {
    let mut bytes = Vec::new();
    let is_clear = |[.., alpha]: [u8; 4]| alpha < u8::MAX;
    if picture.color().has_alpha() && picture.to_rgba8().pixels().any(|pixel| is_clear(pixel.0)) {
        let into = &mut Cursor::new(&mut bytes);
        picture.write_to(into, ImageFormat::Png).ok()?;
        return Some((ImageFormat::Png, bytes));
    }
    let encoder = JpegEncoder::new_with_quality(&mut bytes, QUALITY);
    picture.to_rgb8().write_with_encoder(encoder).ok()?;
    Some((ImageFormat::Jpeg, bytes))
}

#[cfg(test)]
mod tests;
