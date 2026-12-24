//! Numbers the voices' rule files misread, written as they are said before
//! the files see them: a grouped number without its commas, a clock time
//! with its units, two of something, a phone number a digit at a time, and
//! a range with the word between its ends.
//!
//! Both CPU voices read through this, so a change to what it writes raises
//! the readings version of each.

mod clock;
mod phone;
#[cfg(test)]
mod tests;

/// The form of the characters written here, which is the one the voice's
/// lexicon spells its phrases in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tts) enum Script {
    Traditional,
    Simplified,
}

impl Script {
    /// Two, of something counted.
    const fn pair(self) -> char {
        match self {
            Self::Traditional => '兩',
            Self::Simplified => '\u{4e24}',
        }
    }

    const fn oclock(self) -> char {
        match self {
            Self::Traditional => '點',
            Self::Simplified => '\u{70b9}',
        }
    }

    /// One, in a phone number: 幺 on the mainland, 一 in Taiwan.
    const fn one(self) -> char {
        match self {
            Self::Traditional => '一',
            Self::Simplified => '幺',
        }
    }
}

const UNTIL: char = '到';

/// What a 2 is said 兩 before, in either script: a character, or a word of
/// one that is not enough. 月, 日, 號, 樓 and 年 by itself are not here: 2月
/// and 2年級 keep 二.
const COUNTED: &str = "個位名人本張條隻件次家間種份杯碗塊台臺輛天倍點屆例項場週萬億兆歲座支部\
    \u{4e2a}\u{5f20}\u{6761}\u{53ea}\u{95f4}\u{79cd}\u{5757}\u{8f86}\u{70b9}\u{5c4a}\
    \u{9879}\u{573a}\u{5468}\u{4e07}\u{4ebf}\u{5c81}";
const COUNTED_WORDS: [[char; 2]; 11] = [
    ['公', '里'],
    ['公', '分'],
    ['公', '尺'],
    ['公', '斤'],
    ['小', '時'],
    ['小', '\u{65f6}'],
    ['分', '鐘'],
    ['分', '\u{949f}'],
    ['年', '前'],
    ['年', '後'],
    ['年', '\u{540e}'],
];

const RANGES: &str = "-–—~～";
const COLONS: &str = ":：";
/// What joins a number to another as part of something longer.
const JOINS: &str = "-–—~～/:：.,";
/// What against a number makes it no end of a range. A point or a comma
/// may follow one: it ends the clause.
const TOUCHING: &str = "-–—~～/:：";
const ORDINAL: char = '第';

/// `text` with its numbers as they are said, and for each byte of that how
/// many bytes of `text` had been read. Full-width digits and letters, and a
/// typeset apostrophe, come back as ASCII.
pub(super) fn respelled(text: &str, script: Script) -> (String, Vec<usize>) {
    let source = Source {
        characters: text.chars().map(narrow).collect(),
        script,
    };
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(at, character)| at + character.len_utf8())
        .collect();
    let mut written = String::with_capacity(text.len());
    let mut read = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < ends.len() {
        let (said, end) = source.said(at);
        for (character, from) in said {
            written.push(character);
            read.resize(written.len(), ends[from]);
        }
        at = end;
    }
    (written, read)
}

/// A full-width digit or letter as ASCII, and a typeset apostrophe as a
/// typed one.
fn narrow(character: char) -> char {
    match character {
        '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ' => {
            char::from_u32(character as u32 - ('０' as u32 - '0' as u32)).unwrap_or(character)
        }
        '\u{2019}' => '\'',
        _ => character,
    }
}

/// What is written for a stretch of the text, each character with the one
/// it is written for, and where the stretch ends.
type Said = (Vec<(char, usize)>, usize);

struct Source {
    characters: Vec<char>,
    script: Script,
}

impl Source {
    /// What the text is written as from `at`, which is never inside a
    /// number: one is taken whole.
    fn said(&self, at: usize) -> Said {
        if let Some(said) = self.phone(at).or_else(|| self.dialled(at)) {
            return said;
        }
        if !self.is_digit(at) {
            return (vec![(self.characters[at], at)], at + 1);
        }
        let (mut written, end) = self.clock(at).unwrap_or_else(|| self.counted(at));
        if !self.is_range(at, end) {
            return (written, end);
        }
        written.push((UNTIL, end));
        (written, end + 1)
    }

    fn get(&self, at: usize) -> Option<char> {
        self.characters.get(at).copied()
    }

    fn before(&self, at: usize) -> Option<char> {
        self.get(at.checked_sub(1)?)
    }

    fn is_digit(&self, at: usize) -> bool {
        self.get(at)
            .is_some_and(|character| character.is_ascii_digit())
    }

    fn is_one_of(&self, at: usize, characters: &str) -> bool {
        self.get(at)
            .is_some_and(|character| characters.contains(character))
    }

    /// Where the digits from `at` end.
    fn digits(&self, at: usize) -> usize {
        let rest = self.characters.iter().skip(at);
        at + rest
            .take_while(|character| character.is_ascii_digit())
            .count()
    }

    /// Whether `characters` go on at `at`, with a digit after the first.
    fn carries_on(&self, at: usize, characters: &str) -> bool {
        self.is_one_of(at, characters) && self.is_digit(at + 1)
    }

    /// Whether what is before `at` makes a number there part of something
    /// longer: a letter, or one of `characters` after a digit.
    fn continues(&self, at: usize, characters: &str) -> bool {
        let Some(before) = self.before(at) else {
            return false;
        };
        before.is_ascii_alphanumeric()
            || (characters.contains(before) && at >= 2 && self.is_digit(at - 2))
    }

    /// The number at `at`, its point with it and its groups' commas left out.
    fn number(&self, at: usize) -> Said {
        let mut end = self.digits(at);
        let mut digits: Vec<usize> = (at..end).collect();
        let mut grouped = end;
        while self.get(grouped) == Some(',') && self.digits(grouped + 1) == grouped + 4 {
            grouped += 4;
        }
        let is_grouped = end - at <= 3 && self.get(at) != Some('0');
        if grouped > end && is_grouped && !self.carries_on(grouped, ",") {
            digits.extend((end..grouped).filter(|&at| self.is_digit(at)));
            end = grouped;
        }
        if self.carries_on(end, ".") {
            let point = end;
            end = self.digits(point + 1);
            digits.extend(point..end);
        }
        let written = digits.into_iter().map(|at| (self.characters[at], at));
        (written.collect(), end)
    }

    /// A number, its 2 as 兩 where it counts something.
    fn counted(&self, at: usize) -> Said {
        let (mut written, end) = self.number(at);
        let is_pair = written == [('2', at)]
            && !self.continues(at, JOINS)
            && !self.continues(at, "、")
            && !self.follows_ordinal(at)
            && self.is_counted(end);
        if is_pair {
            written[0].0 = self.script.pair();
        }
        (written, end)
    }

    fn follows_ordinal(&self, at: usize) -> bool {
        let spaced = self.before(at) == Some(' ');
        self.before(at - usize::from(spaced)) == Some(ORDINAL)
    }

    /// Whether what is counted stands at `at`, or a space after it.
    fn is_counted(&self, at: usize) -> bool {
        let at = at + usize::from(self.get(at) == Some(' '));
        self.is_one_of(at, COUNTED)
            || COUNTED_WORDS
                .iter()
                .any(|word| self.characters[at..].starts_with(word))
    }

    /// Whether a range starts with what stands from `at` to `end`: two
    /// times, or two numbers of which the first is the smaller, and nothing
    /// further against either.
    fn is_range(&self, at: usize, end: usize) -> bool {
        if !self.carries_on(end, RANGES) {
            return false;
        }
        if self.time(at).is_some() {
            return self.time(end + 1).is_some();
        }
        let (_, last) = self.number(end + 1);
        let touches =
            |character: char| character.is_ascii_alphabetic() || TOUCHING.contains(character);
        let is_apart = self.before(at) != Some('.')
            && !self.before(at).is_some_and(touches)
            && !self.get(last).is_some_and(touches)
            && !self.carries_on(last, ".");
        let (from, to) = (self.value(at), self.value(end + 1));
        is_apart && from.is_some() && from < to
    }

    /// What the number at `at` comes to, unless a zero pads it.
    fn value(&self, at: usize) -> Option<f64> {
        let is_padded = self.get(at) == Some('0') && self.is_digit(at + 1);
        let written: String = self.number(at).0.iter().map(|&(digit, _)| digit).collect();
        (!is_padded).then(|| written.parse().ok())?
    }
}
