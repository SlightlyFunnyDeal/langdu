//! What a chapter's markup means: which tags are blocks, which carry
//! nothing, which are not the book's text at all, and what an entity stands
//! for. Walking a document is the flattener's.

use std::borrow::Cow;

use crate::reader::BlockKind;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart};
use quick_xml::name::LocalName;
use quick_xml::{Reader, XmlVersion};

pub(crate) const TAG_BREAK: &str = "br";
pub(crate) const TAG_RULE: &str = "hr";
pub(crate) const TAG_IMAGE: &str = "img";
pub(crate) const TAG_QUOTE: &str = "blockquote";
pub(crate) const TAG_PREFORMATTED: &str = "pre";

/// Tags whose text is a block of its own. A heading is recognised by its
/// level instead, and `blockquote` sets the kind of what it holds.
pub(crate) const BLOCK_TAGS: &[&str] =
    &["p", "div", "li", "dd", "dt", "figcaption", TAG_PREFORMATTED];

/// Tags whose contents are not the book's text at all.
pub(crate) const SKIPPED_TAGS: &[&str] = &["head", "style", "script", "svg"];

pub(crate) const ATTRIBUTE_ID: &str = "id";
pub(crate) const ATTRIBUTE_SOURCE: &str = "src";
pub(crate) const ATTRIBUTE_ALT: &str = "alt";

pub(crate) const DEEPEST_HEADING: u8 = 6;

/// Reads `markup` as far as it can be made out: end tags are not checked
/// against their openers, and a bare `&` is itself.
pub(crate) fn forgiving(markup: &str) -> Reader<&[u8]> {
    let mut reader = Reader::from_str(markup);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    reader
}

/// What an `&entity;` stands for. One this module's table cannot name is
/// dropped rather than left as its own spelling, which a voice would
/// otherwise read out character by character.
pub(crate) fn resolved(reference: &BytesRef) -> String {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return character.to_string();
    }
    resolve_predefined_entity(reference)
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn tag_of(name: LocalName) -> String {
    name.as_ref().to_lowercase()
}

pub(crate) fn attribute(element: &BytesStart, name: &str) -> String {
    element
        .try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|value| value.normalized_value(XmlVersion::Explicit1_0).ok())
        .map_or_else(String::new, Cow::into_owned)
}

pub(crate) fn block_kind(tag: &str, quoting: bool) -> Option<BlockKind> {
    if let Some(level) = heading_level(tag) {
        return Some(BlockKind::Heading(level));
    }
    if !BLOCK_TAGS.contains(&tag) {
        return None;
    }
    Some(if quoting {
        BlockKind::Quote
    } else {
        BlockKind::Paragraph
    })
}

fn heading_level(tag: &str) -> Option<u8> {
    let level: u8 = tag.strip_prefix('h')?.parse().ok()?;
    (1..=DEEPEST_HEADING).contains(&level).then_some(level)
}

#[cfg(test)]
mod tests {
    use crate::reader::BlockKind;
    use quick_xml::events::{BytesRef, BytesStart};

    use super::{block_kind, heading_level, resolved, tag_of};

    #[test]
    fn a_tag_is_read_without_its_namespace_and_without_its_case() {
        let element = BytesStart::new("epub:P");

        assert_eq!(tag_of(element.local_name()), "p");
    }

    #[test]
    fn only_the_six_heading_levels_are_headings() {
        assert_eq!(heading_level("h1"), Some(1));
        assert_eq!(heading_level("h6"), Some(6));
        for not_a_heading in ["h0", "h7", "hr", "html", "h", "p", "head"] {
            assert_eq!(heading_level(not_a_heading), None, "{not_a_heading}");
        }
    }

    /// A quotation sets the kind of the ordinary blocks inside it, and a
    /// heading keeps its own wherever it stands.
    #[test]
    fn a_quotation_colours_what_it_holds_but_not_a_heading() {
        assert_eq!(block_kind("p", false), Some(BlockKind::Paragraph));
        assert_eq!(block_kind("p", true), Some(BlockKind::Quote));
        assert_eq!(block_kind("h2", true), Some(BlockKind::Heading(2)));
        assert_eq!(block_kind("span", false), None);
        assert_eq!(block_kind("br", false), None);
    }

    #[test]
    fn an_entity_stands_for_what_it_names() {
        assert_eq!(resolved(&BytesRef::new("amp")), "&");
        assert_eq!(resolved(&BytesRef::new("#31532")), "第");
        assert_eq!(resolved(&BytesRef::new("#x7b2c")), "第");
    }

    /// An entity this module cannot name is dropped rather than left as its
    /// own spelling, which a voice would otherwise read out letter by
    /// letter.
    #[test]
    fn an_entity_with_no_meaning_here_is_dropped() {
        assert_eq!(resolved(&BytesRef::new("nosuchentity")), "");
    }
}
