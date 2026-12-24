//! The rules a voice ships for what is written in digits: `OpenFst`
//! transducers over a text's bytes, which write a year, a date or a count
//! out as the words it is read as.

use rustfst::algorithms::compose::compose;
use rustfst::algorithms::{shortest_path, tr_sort};
use rustfst::prelude::*;
use rustfst::utils::acceptor;

use super::composed;
use crate::tts::Error;

type Rule = VectorFst<TropicalWeight>;

/// Rule files, loaded, in the order a text is put through them.
#[derive(Debug)]
pub(in crate::tts) struct Rules {
    rules: Vec<Rule>,
}

impl Rules {
    /// Loads rule files, each an `OpenFst` binary.
    ///
    /// # Errors
    ///
    /// A file is not a transducer `rustfst` reads.
    pub(in crate::tts) fn read(files: &[&[u8]]) -> Result<Self, Error> {
        let rules = files
            .iter()
            .enumerate()
            .map(|(at, file)| {
                let mut rule = Rule::load(file)
                    .map_err(|why| Error::Tokenizer(format!("rule file {at}: {why}")))?;
                tr_sort(&mut rule, ILabelCompare {});
                Ok(rule)
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { rules })
    }

    /// `text` as each rule in turn rewrites it. A rule that accepts none of
    /// a text leaves it as it was.
    #[must_use]
    #[cfg(test)]
    pub(in crate::tts) fn rewrite(&self, text: &str) -> String {
        self.rewrite_aligned(text).0
    }

    /// `text` as each rule in turn rewrites it, and for each byte written
    /// how many bytes of `text` had been read by the time it was: what is
    /// written for a stretch of the text is what was written while it was
    /// read.
    #[must_use]
    pub(in crate::tts) fn rewrite_aligned(&self, text: &str) -> (String, Vec<usize>) {
        let unmoved = (text.to_owned(), (1..=text.len()).collect());
        self.rules.iter().fold(unmoved, |(text, read), rule| {
            let Some((written, read_of_text)) = rewritten(rule, &text) else {
                return (text, read);
            };
            (written, composed(&read_of_text, &read))
        })
    }
}

/// What the cheapest path through `rule` writes for `text`, if there is a
/// path and what it writes is text, with how many bytes of `text` the path
/// had read at each byte it wrote.
fn rewritten(rule: &Rule, text: &str) -> Option<(String, Vec<usize>)> {
    let spelled: Vec<Label> = text.bytes().map(Label::from).collect();
    let spelled: Rule = acceptor(&spelled, TropicalWeight::one());
    let written: Rule = compose::<_, Rule, Rule, _, _, _>(spelled, rule).ok()?;
    let cheapest: Rule = shortest_path(&written).ok()?;
    let mut state = cheapest.start()?;
    let (mut bytes, mut read_at) = (Vec::new(), Vec::new());
    let mut read = 0;
    // The cheapest path is one arc a state, so the first is the only one.
    while let Some(arc) = cheapest.get_trs(state).ok()?.trs().first() {
        read += usize::from(arc.ilabel != EPS_LABEL);
        if arc.olabel != EPS_LABEL {
            bytes.push(u8::try_from(arc.olabel).ok()?);
            read_at.push(read);
        }
        state = arc.nextstate;
    }
    Some((String::from_utf8(bytes).ok()?, read_at))
}

#[cfg(test)]
pub(in crate::tts) use tests::rewriting;

#[cfg(test)]
mod tests {
    use super::*;

    /// A rule that writes `to` for every byte `from` and leaves the rest
    /// of a text as it was.
    pub(in crate::tts) fn rewriting(from: u8, to: &[u8]) -> Vec<u8> {
        let mut rule = Rule::new();
        let start = rule.add_state();
        rule.set_start(start).expect("a state just added");
        rule.set_final(start, TropicalWeight::one())
            .expect("a state just added");
        let arc = |read: Label, written: u8, next| {
            Tr::new(read, Label::from(written), TropicalWeight::one(), next)
        };
        for byte in (1..=u8::MAX).filter(|byte| *byte != from) {
            rule.add_tr(start, arc(Label::from(byte), byte, start))
                .expect("a state just added");
        }
        let mut state = start;
        for (at, &written) in to.iter().enumerate() {
            let read = if at == 0 {
                Label::from(from)
            } else {
                EPS_LABEL
            };
            let next = if at + 1 == to.len() {
                start
            } else {
                rule.add_state()
            };
            rule.add_tr(state, arc(read, written, next))
                .expect("states just added");
            state = next;
        }
        let mut file = Vec::new();
        rule.store(&mut file).expect("a rule that serializes");
        file
    }

    /// A rule that reads the byte `from` as `to` and nothing else.
    fn rule(from: u8, to: u8) -> Vec<u8> {
        let mut rule = Rule::new();
        let start = rule.add_state();
        let end = rule.add_state();
        rule.set_start(start).expect("a state just added");
        rule.set_final(end, TropicalWeight::one())
            .expect("a state just added");
        rule.add_tr(
            start,
            Tr::new(
                Label::from(from),
                Label::from(to),
                TropicalWeight::one(),
                end,
            ),
        )
        .expect("two states just added");
        let mut file = Vec::new();
        rule.store(&mut file).expect("a rule that serializes");
        file
    }

    #[test]
    fn a_text_is_put_through_each_rule_in_order() {
        let (first, second) = (rule(b'1', b'2'), rule(b'2', b'3'));
        let rules = Rules::read(&[&first, &second]).expect("two rules");

        assert_eq!(rules.rewrite("1"), "3");
    }

    #[test]
    fn what_is_written_is_placed_by_how_much_of_the_text_had_been_read() {
        let numeral = rewriting(b'1', "一".as_bytes());
        let rules = Rules::read(&[&numeral]).expect("a rule");

        let (written, read) = rules.rewrite_aligned("a1b");

        assert_eq!(written, "a一b");
        assert_eq!(read, [1, 2, 2, 2, 3]);
    }

    #[test]
    fn a_second_rule_places_what_it_writes_in_the_text_the_first_was_given() {
        let (doubled, numeral) = (rewriting(b'1', b"22"), rewriting(b'2', "二".as_bytes()));
        let rules = Rules::read(&[&doubled, &numeral]).expect("two rules");

        let (written, read) = rules.rewrite_aligned("x1y");

        assert_eq!(written, "x二二y");
        assert_eq!(read, [1, 2, 2, 2, 2, 2, 2, 3]);
    }

    #[test]
    fn a_text_no_rule_accepts_is_left_as_it_was() {
        let only = rule(b'1', b'2');
        let rules = Rules::read(&[&only]).expect("a rule");

        assert_eq!(rules.rewrite("你好"), "你好");
    }

    #[test]
    fn a_file_that_is_no_rule_is_an_error() {
        assert!(matches!(
            Rules::read(&[b"not a transducer"]),
            Err(Error::Tokenizer(_))
        ));
    }
}
