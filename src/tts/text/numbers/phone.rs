//! Numbers read out a digit at a time: a phone number, and one dialled.

use super::{JOINS, Said, Source};

const DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

/// Numbers dialled, and what comes directly before one when it is.
const DIALLED: [&str; 5] = ["110", "113", "119", "120", "165"];
const DIALS: &str = "打撥報\u{62e8}\u{62a5}";
/// What makes a number after 打 or 撥 an amount, besides what is counted.
const AMOUNTS: &str = "分元年";

/// How many digits a phone number with an area code has at the least, and
/// how many one in groups has at the most.
const SHORTEST: usize = 8;
const LONGEST: usize = 12;
/// How many one that starts with 1 has, in one run, as the mainland's
/// mobiles do.
const MOBILE: usize = 11;
/// Fewer digits than this after a number is another number.
const SHORTEST_GROUP: usize = 3;

impl Source {
    /// A phone number a digit at a time, with a pause between its groups.
    pub(super) fn phone(&self, at: usize) -> Option<Said> {
        let is_bracketed = self.is_one_of(at, "(（");
        let first = at + usize::from(is_bracketed);
        if !self.is_one_of(first, "01") || self.continues(at, JOINS) {
            return None;
        }
        let mut end = self.digits(first);
        let run = end - first;
        let mut digits = run;
        if is_bracketed {
            if !self.is_one_of(end, ")）") {
                return None;
            }
            end += 1;
        }
        loop {
            let from = end + usize::from(self.is_one_of(end, "- "));
            let to = self.digits(from);
            if to - from < SHORTEST_GROUP || digits + to - from > LONGEST {
                break;
            }
            digits += to - from;
            end = to;
        }
        let is_phone = if self.get(first) == Some('0') {
            digits >= SHORTEST
        } else {
            run == MOBILE && digits == run && !is_bracketed
        };
        let is_whole = !self.carries_on(end, "-/:：.,");
        (is_phone && is_whole).then(|| (self.dictated(first, end), end))
    }

    /// A number dialled, as 打110, a digit at a time.
    pub(super) fn dialled(&self, at: usize) -> Option<Said> {
        let end = self.digits(at);
        let number: String = self.characters[at..end].iter().collect();
        let is_dialled = DIALLED.contains(&number.as_str())
            && self.before(at).is_some_and(|before| DIALS.contains(before))
            && !self.is_one_of(end, AMOUNTS)
            && !self.is_counted(end)
            && !self.carries_on(end, JOINS);
        is_dialled.then(|| (self.dictated(at, end), end))
    }

    /// The digits from `at` to `end` one at a time, a comma between groups.
    fn dictated(&self, at: usize, end: usize) -> Vec<(char, usize)> {
        let said = |at: usize| match self.characters[at].to_digit(10) {
            Some(1) => Some((self.script.one(), at)),
            Some(value) => Some((DIGITS[value as usize], at)),
            None => self.is_digit(at + 1).then_some((',', at)),
        };
        (at..end).filter_map(said).collect()
    }
}
