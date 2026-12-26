//! Downloading the voices, the recordings, the dictionaries a reader adds and
//! the window's fonts: what `langdu fetch` does.
//!
//! Every file is written beside its name and moved onto it once whole, so a
//! download cut short is never mistaken for one that finished; the next
//! run asks the server for the rest of it rather than all of it again,
//! which matters for checkpoints of gigabytes. A file already in place is
//! left alone, unless it is pinned and no longer holds what its pin says,
//! when it is fetched again: so fetching is safe to repeat.

mod contents;
mod convert;
#[cfg(not(target_arch = "wasm32"))]
mod download;
mod listed;
mod manifest;
mod names;
mod onnx;
#[cfg(target_arch = "wasm32")]
pub mod page;
#[cfg(not(target_arch = "wasm32"))]
mod run;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rust_i18n::t;

pub use self::manifest::FONTS;
use self::manifest::TRANSLATOR_1_7B_DIR;
#[cfg(not(target_arch = "wasm32"))]
use self::run::Run;
use crate::client::paths::{DEFAULT_TRANSLATOR, in_data};
use crate::client::shelf::{self, Shelved, Shelving, dictionaries_dir};
use crate::common::command::IN_A_PAGE;

/// The most said of a fetch still going: the last of it is checked, and may
/// be rewritten, once all of it has arrived.
const NEARLY: u64 = 99;

/// What a file is called while it is still arriving.
const PART: &str = "part";

/// What can be fetched, by the name `langdu fetch` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetchable {
    /// The Qwen3 voice and the 0.6B translator beside it.
    Models,
    /// The Qwen3 voice alone.
    Qwen3,
    /// The 0.6B translator alone.
    Translator,
    /// The larger 1.7B translator.
    Translator1_7b,
    /// Kokoro, a mainland voice that needs no GPU.
    Kokoro,
    /// `PrimeTTS`, three Taiwan voices that need no GPU.
    PrimeTts,
    /// audio-cmn's recordings, which the card plays its word from.
    Recordings,
    /// The Ministry of Education's 《國語辭典簡編本》.
    MoeConcised,
    /// The ministry's 《重編國語辭典修訂本》.
    MoeRevised,
    /// The ministry's 《成語典》.
    MoeIdioms,
    /// The ministry's 《臺灣台語常用詞辭典》.
    MoeTaigi,
    /// The ministry's 《臺灣客語辭典》, 四縣腔.
    MoeHakkaSixian,
    /// The ministry's 《臺灣客語辭典》, 海陸腔.
    MoeHakkaHailu,
    /// The ministry's 《臺灣客語辭典》, 大埔腔.
    MoeHakkaDapu,
    /// The ministry's 《臺灣客語辭典》, 饒平腔.
    MoeHakkaRaoping,
    /// The ministry's 《臺灣客語辭典》, 詔安腔.
    MoeHakkaZhaoan,
    /// The ministry's 《臺灣客語辭典》, 南四縣腔.
    MoeHakkaNansixian,
    /// Soothill and Hodous's dictionary of Chinese Buddhist terms.
    Soothill,
    /// 丁福保《佛學大辭典》.
    Dingfubao,
    /// 《南山律學辭典》.
    Nanshan,
    /// Karashima's glossary of Dharmarakṣa's Lotus Sūtra.
    Dharmaraksa,
    /// 《康熙字典》.
    Kangxi,
    /// NTI Reader's Buddhist terminology.
    NtiTerms,
    /// NTI Reader's Buddhist names of people and places.
    NtiNames,
    /// 慧琳《一切經音義》, as NTI Reader glosses it.
    Huilin,
    /// 佛光山's glossary of Humanistic Buddhism.
    FgsGlossary,
    /// Chinese Notes' Literary Chinese rows.
    CnotesClassical,
    /// HDIC's 宋本玉篇.
    Yupian,
    /// nk2028's 廣韻.
    Guangyun,
    /// The window's text faces, for a build with none in it.
    Fonts,
}

impl Fetchable {
    /// Every one of them, in the order `langdu fetch` lists them.
    pub const ALL: [Self; 30] = [
        Self::Models,
        Self::Qwen3,
        Self::Translator,
        Self::Translator1_7b,
        Self::Kokoro,
        Self::PrimeTts,
        Self::Recordings,
        Self::MoeConcised,
        Self::MoeRevised,
        Self::MoeIdioms,
        Self::MoeTaigi,
        Self::MoeHakkaSixian,
        Self::MoeHakkaHailu,
        Self::MoeHakkaDapu,
        Self::MoeHakkaRaoping,
        Self::MoeHakkaZhaoan,
        Self::MoeHakkaNansixian,
        Self::Soothill,
        Self::Dingfubao,
        Self::Nanshan,
        Self::Dharmaraksa,
        Self::Kangxi,
        Self::NtiTerms,
        Self::NtiNames,
        Self::Huilin,
        Self::FgsGlossary,
        Self::CnotesClassical,
        Self::Yupian,
        Self::Guangyun,
        Self::Fonts,
    ];

    /// The one `langdu fetch` takes `name` for.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        (Self::ALL.into_iter()).find(|what| what.name() == name && what.is_offered())
    }

    /// The translator a fetch would leave in `folder`; none where neither
    /// is left there.
    #[must_use]
    pub fn translator_in(folder: &Path) -> Option<Self> {
        [
            (DEFAULT_TRANSLATOR, Self::Translator),
            (TRANSLATOR_1_7B_DIR, Self::Translator1_7b),
        ]
        .into_iter()
        .find_map(|(dir, what)| (in_data(dir) == folder && what.is_offered()).then_some(what))
    }

    /// Whether this build fetches it: a page of a browser, only its voice.
    fn is_offered(self) -> bool {
        !IN_A_PAGE || self == Self::PrimeTts
    }

    /// Whether fetching this fetches `other`.
    #[must_use]
    pub fn covers(self, other: Self) -> bool {
        self == other || self == Self::Models && matches!(other, Self::Qwen3 | Self::Translator)
    }

    /// Whether this langdu has it built in, so a download of it would be read
    /// by nothing.
    #[must_use]
    pub const fn is_built_in(self) -> bool {
        matches!(self, Self::Fonts) && cfg!(built_in_faces)
    }

    /// What it is, as `langdu fetch --help` says it.
    #[must_use]
    pub fn about(self) -> String {
        t!(format!("cli.fetch.{}", self.name().replace('.', "-"))).into_owned()
    }

    /// The line to run to fetch it.
    #[must_use]
    pub fn fetch_line(self) -> String {
        format!("langdu fetch {}", self.name())
    }

    /// What `langdu fetch` takes to fetch it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Models => "models",
            Self::Qwen3 => "qwen3",
            Self::Translator => "translator",
            Self::Translator1_7b => "1.7b",
            Self::Kokoro => "kokoro",
            Self::PrimeTts => "primetts",
            Self::Recordings => "recordings",
            Self::MoeConcised => "moe-concised",
            Self::MoeRevised => "moe-revised",
            Self::MoeIdioms => "moe-idioms",
            Self::MoeTaigi => "moe-taigi",
            Self::MoeHakkaSixian => "moe-hakka-sixian",
            Self::MoeHakkaHailu => "moe-hakka-hailu",
            Self::MoeHakkaDapu => "moe-hakka-dapu",
            Self::MoeHakkaRaoping => "moe-hakka-raoping",
            Self::MoeHakkaZhaoan => "moe-hakka-zhaoan",
            Self::MoeHakkaNansixian => "moe-hakka-nansixian",
            Self::Soothill => "soothill",
            Self::Dingfubao => "dingfubao",
            Self::Nanshan => "nanshan",
            Self::Dharmaraksa => "dharmaraksa",
            Self::Kangxi => "kangxi",
            Self::NtiTerms => "nti-terms",
            Self::NtiNames => "nti-names",
            Self::Huilin => "huilin",
            Self::FgsGlossary => "fgs-glossary",
            Self::CnotesClassical => "cnotes-classical",
            Self::Yupian => "yupian",
            Self::Guangyun => "guangyun",
            Self::Fonts => "fonts",
        }
    }
}

/// What a fetch did, for whoever asked to be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// This much of the whole fetch is in place, as a whole percent.
    Arriving(u8),
    /// It was there already, and left alone.
    Present(PathBuf),
    /// It was downloaded.
    Downloaded(PathBuf),
    /// The dictionary fetched went on the list, took the place of a listed
    /// one's release, or was there already.
    Shelved(Shelving),
}

impl Fetched {
    /// What the command line says of it; nothing of how far it has got.
    #[must_use]
    pub fn message(&self) -> Option<String> {
        Some(match self {
            Self::Arriving(_) => return None,
            Self::Present(path) => t!("download.present", path = path.display()).into_owned(),
            Self::Downloaded(path) => t!("download.downloaded", path = path.display()).into_owned(),
            Self::Shelved(shelving) => shelving.message(),
        })
    }
}

/// Fetches `what` under `root`, as [`fetch`] does, and puts a dictionary it
/// fetched on `shelf`, writing the list to `config`, as [`shelf::shelve`]
/// does; telling `say` what each step did.
///
/// # Errors
///
/// What [`fetch`] or [`shelf::shelve`] refused.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_shelved(
    what: Fetchable,
    root: &Path,
    shelf: &mut Vec<Shelved>,
    config: &Path,
    say: &mut dyn FnMut(Fetched),
) -> Result<(), String> {
    fetch(what, root, &AtomicBool::default(), say)?;
    let Some((file, naming)) = what.shelved_from(root) else {
        return Ok(());
    };
    let shelving = shelf::shelve(&file, naming, shelf, config, &dictionaries_dir())?;
    say(Fetched::Shelved(shelving));
    Ok(())
}

/// Fetches `what` under `root`, telling `say` what each step did and how far
/// it has got, until `stop` is set: what has arrived of a file by then is kept
/// for the next fetch to go on from.
///
/// # Errors
///
/// A download, a write or an unpacking failed, said with what and why, or it
/// was stopped.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch(
    what: Fetchable,
    root: &Path,
    stop: &AtomicBool,
    say: &mut dyn FnMut(Fetched),
) -> Result<(), String> {
    let contents = what.contents();
    let mut run = Run::new(root, contents.bytes(), stop, say);
    let files = contents.files.into_iter().flatten();
    match what {
        // Written again in place each night, unpinned.
        Fetchable::MoeTaigi => run.fetch_rewritten(files)?,
        _ => run.fetch_all(files)?,
    }
    contents
        .weights
        .map_or(Ok(()), |weights| run.fetch_converted(&weights))
}

fn unfetchable(url: &str, error: &dyn std::fmt::Display) -> String {
    t!("download.unfetchable", url = url, error = error).into_owned()
}

fn unwritable(path: &Path, error: &dyn std::fmt::Display) -> String {
    t!("download.unwritable", path = path.display(), error = error).into_owned()
}

fn unpackable(path: &Path, error: &dyn std::fmt::Display) -> String {
    t!("download.unpackable", path = path.display(), error = error).into_owned()
}
