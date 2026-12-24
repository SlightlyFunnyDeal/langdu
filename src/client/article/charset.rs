//! A page's bytes read as the text they were written in: in the encoding
//! its answer's type names, else the one its markup names near the top,
//! else UTF-8 - a byte-order mark overriding either, as a browser reads it.

use std::borrow::Cow;

use encoding_rs::{BIG5, Encoding, GBK, UTF_8};

/// How far into a page its markup is looked through for an encoding.
const SNIFFED: usize = 1024;

/// What names an encoding, in a type and in markup alike.
const CHARSET: &str = "charset=";

/// A page is garbled where more than one in this many of its characters
/// outside ASCII does not read. A page read in the wrong encoding, where
/// that gave errors at all, had more than one in 100.
const ONE_UNREAD_IN: usize = 200;

/// `bytes` as text, in the encoding `content_type` or the page names, with
/// U+FFFD where the odd character does not read as it.
///
/// # Errors
///
/// The encoding tried, by name, where too much of the page does not read as
/// it.
pub(super) fn decoded<'a>(
    bytes: &'a [u8],
    content_type: Option<&str>,
) -> Result<Cow<'a, str>, &'static str> {
    let top = String::from_utf8_lossy(&bytes[..bytes.len().min(SNIFFED)]);
    let names = [content_type.and_then(name_in), name_in(&top)];
    // A name the web's standard lacks counts only where neither is one it
    // has: a browser passes over it for what the markup says.
    let encoding = (names.iter().flatten())
        .find_map(|name| Encoding::for_label(name.as_bytes()))
        .or_else(|| names.iter().flatten().find_map(|name| by_code_page(name)))
        .unwrap_or(UTF_8);
    let (text, used, had_errors) = encoding.decode(bytes);
    if had_errors && is_garbled(&text) {
        return Err(used.name());
    }
    Ok(text)
}

/// Whether too much of `text` did not read. ASCII is left out of the count:
/// a page's markup would hide a body that is all errors.
fn is_garbled(text: &str) -> bool {
    let unread = text.matches(char::REPLACEMENT_CHARACTER).count();
    let beyond_ascii = text.chars().filter(|c| !c.is_ascii()).count();
    unread * ONE_UNREAD_IN > beyond_ascii
}

/// What the first `charset=` in `text` names, in lower case.
fn name_in(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let at = lower.find(CHARSET)? + CHARSET.len();
    let label = lower[at..].trim_start_matches(['"', '\'']);
    let end = label
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')))
        .unwrap_or(label.len());
    Some(label[..end].to_owned())
}

/// The encoding of the Windows code page `name` gives the number of, whatever
/// letters are before it: Java calls Big5 `MS950`.
fn by_code_page(name: &str) -> Option<&'static Encoding> {
    match name.trim_start_matches(|c: char| !c.is_ascii_digit()) {
        "936" => Some(GBK),
        "950" => Some(BIG5),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use encoding_rs::{BIG5, GBK};

    use super::{ONE_UNREAD_IN, decoded};

    const TEXT: &str = "颱風來襲，各地嚴陣以待。";
    const HTML: Option<&str> = Some("text/html");

    fn page(head: &str, encoded: &[u8]) -> Vec<u8> {
        [
            format!("<html><head>{head}</head><body>").as_bytes(),
            encoded,
        ]
        .concat()
    }

    #[test]
    fn the_answers_type_names_the_encoding() {
        let (big5, _, _) = BIG5.encode(TEXT);

        assert_eq!(
            decoded(&big5, Some("text/html; charset=Big5")).as_deref(),
            Ok(TEXT)
        );
    }

    #[test]
    fn the_markup_names_it_where_the_type_does_not() {
        let (gbk, _, _) = GBK.encode(TEXT);
        for head in [
            r#"<meta charset="gb2312">"#,
            r#"<meta http-equiv="Content-Type" content="text/html; charset=GBK">"#,
        ] {
            let bytes = page(head, &gbk);
            let read = decoded(&bytes, HTML).expect("read");

            assert!(read.ends_with(TEXT), "{head}: {read}");
        }
    }

    #[test]
    fn the_type_is_believed_over_the_markup() {
        let (big5, _, _) = BIG5.encode(TEXT);
        let bytes = page(r#"<meta charset="gbk">"#, &big5);
        let read = decoded(&bytes, Some("text/html; charset=big5"));

        assert!(read.expect("read").ends_with(TEXT));
    }

    #[test]
    fn a_byte_order_mark_or_nothing_is_utf8() {
        let marked = ["\u{feff}", TEXT].concat();

        assert_eq!(decoded(marked.as_bytes(), None).as_deref(), Ok(TEXT));
        assert_eq!(
            decoded(TEXT.as_bytes(), Some("text/html; charset=nonsense")).as_deref(),
            Ok(TEXT)
        );
    }

    #[test]
    fn a_code_pages_number_names_its_encoding() {
        for (encoding, names) in [
            (BIG5, ["MS950", "cp950", "windows-950", "x-windows-950"]),
            (GBK, ["MS936", "cp936", "windows-936", "x-mswin-936"]),
        ] {
            let (bytes, _, _) = encoding.encode(TEXT);
            for name in names {
                let html = format!("text/html;charset={name}");
                assert_eq!(decoded(&bytes, Some(&html)).as_deref(), Ok(TEXT), "{name}");

                let marked = page(&format!(r#"<meta charset="{name}">"#), &bytes);
                let read = decoded(&marked, HTML).expect("read");
                assert!(read.ends_with(TEXT), "{name}: {read}");
            }
        }
    }

    #[test]
    fn the_markup_is_believed_over_a_code_page_in_the_type() {
        let bytes = page(r#"<meta charset="utf-8">"#, TEXT.as_bytes());
        let read = decoded(&bytes, Some("text/html;charset=MS950"));

        assert!(read.expect("read").ends_with(TEXT));
    }

    #[test]
    fn a_page_opens_with_the_odd_character_unread() {
        let one_unread = |read: usize| page("", &["颱".repeat(read).as_bytes(), b"\xff"].concat());

        let bytes = one_unread(ONE_UNREAD_IN - 1);
        let read = decoded(&bytes, HTML).expect("read");
        assert!(read.ends_with("颱\u{fffd}"), "{read}");

        assert_eq!(decoded(&one_unread(ONE_UNREAD_IN - 2), HTML), Err("UTF-8"));
    }

    /// The decoder answers a whole page in such an encoding with one U+FFFD.
    #[test]
    fn an_encoding_the_web_has_dropped_is_refused() {
        assert_eq!(
            decoded(b"~{WTVR~}", Some("text/html; charset=hz-gb-2312")),
            Err("replacement")
        );
    }

    #[test]
    fn bytes_that_do_not_read_as_named_are_refused() {
        let (big5, _, _) = BIG5.encode(TEXT);

        assert_eq!(
            decoded(&big5, Some("text/html; charset=utf-8")),
            Err("UTF-8")
        );
    }
}
