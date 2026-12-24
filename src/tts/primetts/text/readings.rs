//! Readings the lexicon is corrected with as it is loaded.
//!
//! The voice was trained on what g2pW reads, so that is what a row is held
//! to. Each was found by reading some eight hundred sentences of Taiwan
//! text both ways - the lexicon over a reader's words, and g2pW - and is
//! one g2pW gave every time the two differed; the rows marked heard were
//! also picked out by ear from clips of both. The rows marked measured are
//! from 3,300 sentences more, each read g2pW's way in every one of the
//! lexicon's phrases tried that has it.
//!
//! One known limit: 地 alone is read as the particle, ㄉㄜ5, where g2pW
//! gives ㄉㄧ4 to one that is ground. No rule over its neighbours held up on
//! sentences it was not drawn from.

/// Which reading of a text this is. Raised when a row here, a tone rule or
/// what numbers are written as changes what a sentence is said as, so that
/// a clip kept under the old one is made again.
pub(in crate::tts::primetts) const VERSION: u32 = 2;

/// A character and what it is read as alone.
pub(super) const CHARACTERS: &[(char, &str)] = &[
    // What the number rules write that the lexicon misreads or lacks.
    ('\u{4e07}', "ㄨㄢ4"),
    ('\u{4ebf}', "ㄧ4"),
    // One, dialled, which the lexicon reads as 麼.
    ('幺', "ㄧㄠ1"),
    // Particles, which the lexicon gives in the first tone.
    ('嗎', "ㄇㄚ5"),
    ('呢', "ㄋㄜ5"),
    ('吧', "ㄅㄚ5"),
    ('啊', "ㄚ5"),
    ('呀', "ㄧㄚ5"),
    // Being, not for: g2pW's reading of four in five that stand alone.
    ('為', "ㄨㄟ2"),
];

/// A phrase and the syllables it is read as wherever the lexicon holds
/// it: as an entry of its own and inside every longer one.
pub(super) const PHRASES: &[(&str, &str)] = &[
    // Heard.
    ("參與", "ㄘㄢ1 ㄩ4"),
    ("當作", "ㄉㄤ4 ㄗㄨㄛ4"),
    // Measured. 教 is ㄐㄧㄠ1 elsewhere.
    ("教學", "ㄐㄧㄠ4 ㄒㄩㄝ2"),
    ("教導", "ㄐㄧㄠ4 ㄉㄠ3"),
];

/// A character, a reading the lexicon gives it that the voice was not
/// trained on, and the one it was: replaced wherever the character is
/// read that way.
pub(super) const VARIANTS: &[(char, &str, &str)] = &[
    // Heard.
    ('較', "ㄐㄧㄠ3", "ㄐㄧㄠ4"),
    ('亞', "ㄧㄚ3", "ㄧㄚ4"),
    ('麼', "ㄇㄛ5", "ㄇㄜ5"),
    // Measured.
    ('伐', "ㄈㄚ2", "ㄈㄚ1"),
    ('俄', "ㄜ4", "ㄜ2"),
    ('們', "ㄇㄣ2", "ㄇㄣ5"),
    ('刻', "ㄎㄜ1", "ㄎㄜ4"),
    ('召', "ㄓㄠ1", "ㄓㄠ4"),
    ('怎', "ㄗㄜ3", "ㄗㄣ3"),
    ('播', "ㄅㄛ1", "ㄅㄛ4"),
    ('放', "ㄈㄤ3", "ㄈㄤ4"),
    ('法', "ㄈㄚ4", "ㄈㄚ3"),
    ('波', "ㄆㄛ1", "ㄅㄛ1"),
    ('混', "ㄏㄨㄣ3", "ㄏㄨㄣ4"),
    ('耶', "ㄧㄝ1", "ㄧㄝ2"),
    ('聘', "ㄆㄧㄣ4", "ㄆㄧㄥ4"),
    ('茲', "ㄘ2", "ㄗ1"),
    ('賜', "ㄘ4", "ㄙ4"),
];
