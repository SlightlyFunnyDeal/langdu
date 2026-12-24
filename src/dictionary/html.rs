//! An entry written in HTML, Pango's markup or XDXF, read into lines and
//! runs.
//!
//! Not a browser's parser: what a dictionary's markup needs, as `MDict`'s and
//! `StarDict`'s write it. Lines come from block elements and `display:block`,
//! indents from `margin-left`, `padding-left` and `text-indent` in `em`,
//! Emphasis from bold, italic and colour, and References from `entry://`
//! links and XDXF's `<kref>`. Colour carries no meaning a generic reader
//! could name, so nothing becomes a Label or an Example here.

use std::borrow::Cow;

use quick_xml::escape::resolve_html5_entity;

use crate::dictionary::entry::{Body, MAX_INDENT, RunKind};

/// Elements that start and end a line.
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "table",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "dt",
    "dd",
    "blockquote",
];
/// Elements that end the line they appear in and hold nothing.
const BREAKS: &[&str] = &["br", "hr"];
/// Elements that never close.
const VOID: &[&str] = &["br", "hr", "img", "meta", "link", "input", "source", "wbr"];
/// Elements whose content is never text.
const RAW: &[&str] = &["script", "style"];
/// Elements that set their text apart.
const EMPHASIS: &[&str] = &["b", "strong", "i", "em", "u"];
/// The longest an entity's name runs, `&CounterClockwiseContourIntegral;`
/// with its ampersand.
const LONGEST_ENTITY: usize = 33;
/// What stands where an entry has a picture, which the card cannot draw: the
/// mark the page has for one.
const PICTURE: &str = "〔圖〕";
/// What a link to another entry starts with.
const ENTRY_LINK: &str = "entry://";

/// One open element and what it does to the text inside it.
struct Element {
    name: String,
    kind: Option<RunKind>,
    is_hidden: bool,
    is_block: bool,
    indent: u8,
}

/// `html`, read into `body`.
pub(crate) fn read(html: &str, body: &mut Body) {
    let mut open: Vec<Element> = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let next = rest
            .match_indices('<')
            .find(|(at, _)| rest[at + 1..].starts_with(opens_tag));
        let Some((at, _)) = next else {
            text(rest, &open, body);
            break;
        };
        text(&rest[..at], &open, body);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            text(rest, &open, body);
            break;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            close(&name.trim().to_lowercase(), &mut open, body);
            continue;
        }
        let name = tag_name(tag);
        if RAW.contains(&name.as_str()) {
            let closing = format!("</{name}");
            rest = rest
                .to_ascii_lowercase()
                .find(&closing)
                .and_then(|at| rest[at..].find('>').map(|end| &rest[at + end + 1..]))
                .unwrap_or("");
            continue;
        }
        start(&name, tag, &mut open, body);
    }
}

/// Whether a `<` before `next` starts a tag, by HTML's rule; before anything
/// else it is a less-than sign, as in `(< skt. viśrabdha)`.
const fn opens_tag(next: char) -> bool {
    next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?')
}

fn tag_name(tag: &str) -> String {
    tag.split(|c: char| c.is_whitespace() || c == '/')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

fn start(name: &str, tag: &str, open: &mut Vec<Element>, body: &mut Body) {
    let style = attribute(tag, "style").unwrap_or_default().to_lowercase();
    if BREAKS.contains(&name) {
        // A break's own margin is how `stardict` marks a line led by a tab.
        body.line(indent_of(open).saturating_add(ems(&style)));
        return;
    }
    // A picture in a link is a button, as MDict's to hear a word is.
    if name == "img" && !open.iter().any(|element| element.name == "a") {
        text(PICTURE, open, body);
    }
    if VOID.contains(&name) || tag.ends_with('/') {
        return;
    }
    let is_block = BLOCKS.contains(&name) || has_style(&style, "display", "block");
    let kind = match name {
        "a" => attribute(tag, "href")
            .filter(|href| href.starts_with(ENTRY_LINK))
            .map(|_| RunKind::Reference),
        "kref" => Some(RunKind::Reference),
        _ => is_set_apart(name, tag, &style).then_some(RunKind::Emphasis),
    };
    let indent = if is_block { ems(&style) } else { 0 };
    open.push(Element {
        name: name.to_owned(),
        kind,
        is_hidden: has_style(&style, "display", "none"),
        is_block,
        indent,
    });
    if is_block {
        body.line(indent_of(open));
    }
}

/// Whether an element sets its text apart by its look: its name, a colour,
/// or what Pango writes on a `span` in place of CSS.
fn is_set_apart(name: &str, tag: &str, style: &str) -> bool {
    let has = |property, value| attribute(tag, property) == Some(value);
    EMPHASIS.contains(&name)
        || style
            .split(';')
            .any(|rule| rule.trim().starts_with("color"))
        || (matches!(name, "font" | "span") && attribute(tag, "color").is_some())
        || (name == "span"
            && (style == "italic" || has("weight", "bold") || has("underline", "single")))
}

fn close(name: &str, open: &mut Vec<Element>, body: &mut Body) {
    let Some(at) = open.iter().rposition(|element| element.name == name) else {
        return;
    };
    let was_block = open[at..].iter().any(|element| element.is_block);
    open.truncate(at);
    if was_block {
        body.line(indent_of(open));
    }
}

fn text(raw: &str, open: &[Element], body: &mut Body) {
    if raw.is_empty() || open.iter().any(|element| element.is_hidden) {
        return;
    }
    let kind = open
        .iter()
        .rev()
        .find_map(|element| element.kind)
        .unwrap_or(RunKind::Plain);
    let unescaped = entities(raw);
    let collapsed = collapse(&unescaped);
    body.push(kind, &collapsed);
}

fn indent_of(open: &[Element]) -> u8 {
    open.iter()
        .map(|element| element.indent)
        .fold(0, u8::saturating_add)
}

/// Runs of whitespace as one space, as a browser draws them.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut was_space = false;
    for character in text.chars() {
        let is_space =
            character.is_whitespace() && character != '\u{a0}' && character != '\u{3000}';
        if is_space {
            if !was_space {
                out.push(' ');
            }
        } else {
            out.push(if character == '\u{a0}' {
                ' '
            } else {
                character
            });
        }
        was_space = is_space;
    }
    out
}

/// An attribute's value, quoted or not; `name` in lowercase, since a tag's
/// attributes are matched whatever case they are written in.
pub(crate) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let is_whole = lower[..at].ends_with(|c: char| c.is_whitespace());
        let after = lower[from..].trim_start();
        if !is_whole || !after.starts_with('=') {
            continue;
        }
        let value_at = tag.len() - after.len() + 1;
        let value = tag[value_at..].trim_start();
        return Some(match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or_default(),
            _ => value
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or_default(),
        });
    }
    None
}

fn has_style(style: &str, property: &str, value: &str) -> bool {
    style.split(';').any(|rule| {
        rule.split_once(':')
            .is_some_and(|(name, set)| name.trim() == property && set.trim() == value)
    })
}

/// How many `em` a block's first line is set in: its left margin and
/// padding, less a hanging `text-indent`, which is how a dictionary sets a
/// label out to the left of the lines it wraps into.
fn ems(style: &str) -> u8 {
    let total: f32 = style
        .split(';')
        .filter_map(|rule| rule.split_once(':'))
        .filter(|(name, _)| matches!(name.trim(), "margin-left" | "padding-left" | "text-indent"))
        .filter_map(|(_, value)| value.trim().strip_suffix("em")?.trim().parse::<f32>().ok())
        .sum();
    total.round().clamp(0.0, f32::from(MAX_INDENT)) as u8
}

/// Every named entity HTML5 has, and every numeric one; a stray `&` stays.
pub(crate) fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest
            .find(';')
            .filter(|&end| end <= LONGEST_ENTITY)
            .and_then(|end| entity(&rest[1..end]).map(|character| (character, end + 1)));
        if let Some((character, length)) = decoded {
            out.push_str(&character);
            rest = &rest[length..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// What one entity stands for: a number's character, or an HTML5 name's
/// text as quick-xml's table has it.
pub(super) fn entity(name: &str) -> Option<Cow<'static, str>> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).map(|character| Cow::Owned(character.to_string()));
    }
    resolve_html5_entity(name).map(Cow::Borrowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::index::Builder;

    fn lines(html: &str) -> Vec<(u8, Vec<(RunKind, String)>)> {
        let mut body = Body::new();
        read(html, &mut body);
        let mut builder = Builder::new("網頁");
        builder.push(["字"], None, body).expect("it fits");
        let dictionary = builder.finish().expect("it holds the entry").dictionary;
        let entry = dictionary.look_up("字")[0];
        entry
            .lines()
            .map(|line| {
                let runs = line
                    .runs
                    .iter()
                    .map(|run| (run.kind, run.text.to_owned()))
                    .collect();
                (line.indent, runs)
            })
            .collect()
    }

    fn texts(html: &str) -> Vec<String> {
        lines(html)
            .into_iter()
            .map(|(_, runs)| runs.into_iter().map(|(_, text)| text).collect())
            .collect()
    }

    /// The shape 教育部重編國語辭典's style sheet expands into.
    #[test]
    fn display_block_spans_are_lines_indented_by_their_padding() {
        let html = r#"<span style="margin-left:4em;text-indent:-3em;display:block"><font color=#000088>注音</font>：ㄌㄤˇ</span><span style="padding-left:2em;display:block">高聲的誦讀詩文。<span style="color:#0040B0">例</span>&nbsp;如：「朗讀。」</span>"#;
        let read = lines(html);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].0, 0);
        assert_eq!(read[1].0, 1);
        assert_eq!(read[0].1[0], (RunKind::Emphasis, "注音".to_owned()));
        assert_eq!(read[1].1[1], (RunKind::Emphasis, "例".to_owned()));
        assert_eq!(texts(html)[1], "高聲的誦讀詩文。例 如：「朗讀。」");
    }

    #[test]
    fn hidden_elements_scripts_and_styles_say_nothing() {
        let html = r#"<style>a{color:red}</style><script>var x = "<b>";</script>見<span style="display: none">藏</span>到<!-- 註 -->"#;
        assert_eq!(texts(html), ["見到"]);
    }

    #[test]
    fn an_entry_link_is_a_reference_and_another_link_is_text() {
        let read =
            lines(r#"參見<a href="entry://默讀">默讀</a>與<a href="https://example.org">網站</a>"#);
        assert_eq!(
            read[0].1,
            [
                (RunKind::Plain, "參見".to_owned()),
                (RunKind::Reference, "默讀".to_owned()),
                (RunKind::Plain, "與網站".to_owned()),
            ]
        );
    }

    #[test]
    fn a_pango_spans_attributes_are_emphasis() {
        for attributes in [
            r##"color="#1f9854""##,
            r#"weight="bold""#,
            r#"underline="single""#,
            r#"style="italic""#,
        ] {
            assert_eq!(
                lines(&format!("亦名：<span {attributes}>戒經</span>"))[0].1,
                [
                    (RunKind::Plain, "亦名：".to_owned()),
                    (RunKind::Emphasis, "戒經".to_owned()),
                ],
                "{attributes}"
            );
        }
        assert_eq!(
            lines(r#"<span weight="normal">戒經</span>"#)[0].1,
            [(RunKind::Plain, "戒經".to_owned())]
        );
    }

    #[test]
    fn an_xdxf_kref_is_a_reference() {
        assert_eq!(
            lines(r#"見<kref k="和南">【參見：和南】</kref>"#)[0].1,
            [
                (RunKind::Plain, "見".to_owned()),
                (RunKind::Reference, "【參見：和南】".to_owned()),
            ]
        );
    }

    #[test]
    fn a_picture_is_marked_unless_it_is_a_button() {
        assert_eq!(
            texts(r#"頭書「<img src="DF-81D4.png" />」之形"#),
            ["頭書「〔圖〕」之形"]
        );
        assert_eq!(
            texts(r#"朗讀<a href="sound://1.mp3"><img src="play.png"></a>"#),
            ["朗讀"]
        );
    }

    #[test]
    fn a_less_than_sign_before_no_tag_is_text() {
        assert_eq!(
            texts("信(< skt. a<b>信</b>) S<1> <火果>"),
            ["信(< skt. a信) S<1> <火果>"]
        );
        assert_eq!(texts("末<"), ["末<"]);
    }

    #[test]
    fn breaks_and_blocks_start_lines_and_whitespace_collapses() {
        assert_eq!(
            texts("<p>一\n  二</p><p>三<br>四</p><div><div>五</div></div>"),
            ["一 二", "三", "四", "五"]
        );
    }

    #[test]
    fn entities_decode_and_a_stray_ampersand_stays() {
        assert_eq!(
            texts("A&amp;B &#22909; &#x597D; &lt;x&gt; R&D &bogus; &eacute;&rarr;"),
            ["A&B 好 好 <x> R&D &bogus; é→"]
        );
    }

    #[test]
    fn unclosed_and_mismatched_tags_do_not_lose_text() {
        assert_eq!(texts("<b>粗<i>斜</b>後</i>尾<p>段"), ["粗斜後尾", "段"]);
    }
}
