//! A clock time, `8:30`, with its units.

use super::{COLONS, RANGES, Said, Source};

/// What makes a time part of something longer, as 12:34:56.
const CARRIES: &str = ":：./";

const MINUTE: char = '分';

const LAST_HOUR: u32 = 23;
const LAST_MINUTE: u32 = 59;

impl Source {
    /// Where the clock time at `at` has its colon, and where it ends.
    pub(super) fn time(&self, at: usize) -> Option<(usize, usize)> {
        let colon = self.digits(at);
        let end = self.digits(colon + 1);
        let within = |from: usize, to: usize, last: u32| {
            let value: String = self.characters[from..to].iter().collect();
            value.parse().is_ok_and(|value: u32| value <= last)
        };
        let is_time = (1..=2).contains(&(colon - at))
            && self.is_one_of(colon, COLONS)
            && end == colon + 3
            && within(at, colon, LAST_HOUR)
            && within(colon + 1, end, LAST_MINUTE)
            && !self.continues(at, CARRIES)
            && !self.carries_on(end, CARRIES);
        is_time.then_some((colon, end))
    }

    /// A clock time with its units. One with a range to what is no time is
    /// a chapter and its verses.
    pub(super) fn clock(&self, at: usize) -> Option<Said> {
        let (colon, end) = self.time(at)?;
        if self.carries_on(end, RANGES) && self.time(end + 1).is_none() {
            return None;
        }
        let hour = at + usize::from(colon == at + 2 && self.get(at) == Some('0'));
        let digit = |at: usize| (self.characters[at], at);
        let mut written: Vec<(char, usize)> = (hour..colon).map(digit).collect();
        if written == [('2', hour)] {
            written[0].0 = self.script.pair();
        }
        written.push((self.script.oclock(), colon));
        if self.characters[colon + 1..end] != ['0', '0'] {
            written.extend((colon + 1..end).map(digit));
            written.push((MINUTE, end - 1));
        }
        Some((written, end))
    }
}
