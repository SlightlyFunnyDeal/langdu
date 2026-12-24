//! The SMIL that pairs a chapter's sentences with the clips reading them.
//!
//! One `<par>` per sentence the caller answered for: a `<text>` naming the
//! sentence's own `<span>`, and an `<audio>` naming the whole clip. No clip
//! times and no word-level pairs - the reader's word timeline is an
//! estimate, and writing an estimate as timing would be inventing data.

use std::fmt::Write as _;
use std::time::Duration;

use quick_xml::escape::escape;

/// Seconds in a minute, and minutes in an hour.
const PER_UNIT: u64 = 60;

/// One sentence paired with the clip that reads it.
pub(crate) struct Paired {
    /// The `<span>` the sentence sits in, inside the chapter's document.
    pub anchor: String,
    /// The clip's file, relative to the archive's package directory.
    pub audio: String,
    pub duration: Duration,
}

/// Writes one chapter's overlay, and returns it with what it lasts.
pub(crate) fn author_overlay(chapter_href: &str, paired: &[Paired]) -> (String, Duration) {
    let mut body = String::new();
    let mut lasting = Duration::ZERO;

    for (index, one) in paired.iter().enumerate() {
        let _ = write!(
            body,
            "    <par id=\"p{}\">\n      \
             <text src=\"../{}#{}\"/>\n      \
             <audio src=\"../{}\"/>\n    \
             </par>\n",
            index + 1,
            escape(chapter_href),
            escape(&one.anchor),
            escape(&one.audio),
        );
        lasting += one.duration;
    }

    let smil = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <smil xmlns=\"http://www.w3.org/ns/SMIL\" \
         xmlns:epub=\"http://www.idpf.org/2007/ops\" version=\"3.0\">\n  \
         <body>\n{body}  </body>\n\
         </smil>\n"
    );
    (smil, lasting)
}

/// A duration as the clock value the media overlay metadata is stated in.
pub(crate) fn clock(lasting: Duration) -> String {
    let seconds = lasting.as_secs();
    let millis = lasting.subsec_millis();
    format!(
        "{}:{:02}:{:02}.{millis:03}",
        seconds / (PER_UNIT * PER_UNIT),
        (seconds / PER_UNIT) % PER_UNIT,
        seconds % PER_UNIT,
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Paired, author_overlay, clock};

    #[test]
    fn a_clock_value_counts_from_hours_down_to_milliseconds() {
        assert_eq!(clock(Duration::ZERO), "0:00:00.000");
        assert_eq!(clock(Duration::from_secs_f32(1.5)), "0:00:01.500");
        assert_eq!(clock(Duration::from_secs(3_661)), "1:01:01.000");
        assert_eq!(clock(Duration::from_hours(20)), "20:00:00.000");
    }

    /// A pair points out of the overlay's own directory at the chapter and
    /// at the clip, since the three sit apart in the archive.
    #[test]
    fn a_pair_names_the_span_and_the_whole_clip() {
        let (smil, lasting) = author_overlay(
            "text/chapter-001.xhtml",
            &[
                Paired {
                    anchor: "s1".to_owned(),
                    audio: "audio/aaaa.opus".to_owned(),
                    duration: Duration::from_secs(1),
                },
                Paired {
                    anchor: "s2".to_owned(),
                    audio: "audio/bbbb.opus".to_owned(),
                    duration: Duration::from_millis(800),
                },
            ],
        );

        assert!(smil.contains("<text src=\"../text/chapter-001.xhtml#s1\"/>"));
        assert!(smil.contains("<audio src=\"../audio/bbbb.opus\"/>"));
        assert!(!smil.contains("clipBegin"), "no clip times are written");
        assert_eq!(lasting, Duration::from_millis(1_800));
    }
}
