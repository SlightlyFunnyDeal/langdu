//! What a fetch lists as a dictionary: its files, the name and credit it
//! is listed under, and how a file published as delimited text is read.

use std::path::{Path, PathBuf};

use super::Fetchable;
use super::manifest::{
    self, CNOTES, DHARMARAKSA, DINGFUBAO, FGS_GLOSSARY, GUANGYUN, HUILIN, KANGXI, MOE_CONCISED,
    MOE_HAKKA_DAPU, MOE_HAKKA_HAILU, MOE_HAKKA_NANSIXIAN, MOE_HAKKA_RAOPING, MOE_HAKKA_SIXIAN,
    MOE_HAKKA_ZHAOAN, MOE_IDIOMS, MOE_REVISED, MOE_TAIGI, NANSHAN, NTI_NAMES, NTI_TERMS, SOOTHILL,
    YUPIAN,
};
use super::names;
use crate::client::shelf::{Naming, Shelved, Staged, stage_as};
use crate::dictionary::{Layout, moe};

impl Fetchable {
    /// The file a fetch into `root` left its dictionary in, and how that is
    /// listed; none for what is not a dictionary.
    pub(super) fn shelved_from(self, root: &Path) -> Option<(PathBuf, Naming<'static>)> {
        let listed = self.dictionary()?;
        Some((listed.files.first()?.under(root), self.naming()?))
    }

    /// How the dictionary this fetches is listed; none for what is not one.
    pub(crate) fn naming(self) -> Option<Naming<'static>> {
        self.dictionary().map(|listed| Naming {
            fetch: self.name(),
            name: Some(listed.name),
            credit: listed.credit,
            layout: listed.layout,
        })
    }

    /// What fetches the dictionary that is published in a file called `name`.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn publishing(name: &str) -> Option<Self> {
        let is_it = |url: &str| url.rsplit('/').next() == Some(name);
        (Self::ALL.into_iter()).find(|what| what.dictionary_url().is_some_and(is_it))
    }

    /// Where the dictionary this fetches is published; none for what is not
    /// one.
    #[must_use]
    pub fn dictionary_url(self) -> Option<&'static str> {
        self.dictionary()?.files.first().map(|file| file.url)
    }

    /// What the dictionary this fetches is listed as; none for what is not
    /// a dictionary.
    #[must_use]
    pub fn dictionary_name(self) -> Option<&'static str> {
        self.dictionary().map(|one| one.name)
    }

    /// Whether `rows` list the dictionary this fetches.
    #[must_use]
    pub fn is_listed_in(self, rows: &[Shelved]) -> bool {
        rows.iter().any(|row| self.lists(row))
    }

    /// The fetch `row` came from, if it came from one.
    #[must_use]
    pub fn listing(row: &Shelved) -> Option<Self> {
        Self::ALL.into_iter().find(|what| what.lists(row))
    }

    /// Whether `row` is the dictionary this fetches, by the fetch it
    /// records or, where it was written before rows recorded one, by its
    /// name.
    #[must_use]
    pub fn lists(self, row: &Shelved) -> bool {
        row.fetched.as_deref() == Some(self.name())
            || self.dictionary_name() == Some(row.name.as_str())
    }

    /// The dictionary a fetch into `root` left there, compiled into `dir`
    /// and not yet listed; none for what is not a dictionary.
    ///
    /// # Errors
    ///
    /// What [`stage_as`] refused.
    pub fn staged_from(self, root: &Path, dir: &Path) -> Result<Option<Staged>, String> {
        self.shelved_from(root)
            .map(|(file, naming)| stage_as(&file, &naming, dir))
            .transpose()
    }

    /// The dictionary this fetches to list; none for what is not one.
    pub(super) const fn dictionary(self) -> Option<Listed> {
        let one = std::slice::from_ref;
        Some(match self {
            Self::MoeConcised => plain(&MOE_CONCISED, moe::CONCISED, None),
            Self::MoeRevised => plain(&MOE_REVISED, moe::REVISED, None),
            Self::MoeIdioms => plain(&MOE_IDIOMS, moe::IDIOMS, None),
            Self::MoeTaigi => plain(one(&MOE_TAIGI), moe::TAIGI, None),
            Self::MoeHakkaSixian => plain(one(&MOE_HAKKA_SIXIAN), names::HAKKA_SIXIAN, None),
            Self::MoeHakkaHailu => plain(one(&MOE_HAKKA_HAILU), names::HAKKA_HAILU, None),
            Self::MoeHakkaDapu => plain(one(&MOE_HAKKA_DAPU), names::HAKKA_DAPU, None),
            Self::MoeHakkaRaoping => plain(one(&MOE_HAKKA_RAOPING), names::HAKKA_RAOPING, None),
            Self::MoeHakkaZhaoan => plain(one(&MOE_HAKKA_ZHAOAN), names::HAKKA_ZHAOAN, None),
            Self::MoeHakkaNansixian => {
                plain(one(&MOE_HAKKA_NANSIXIAN), names::HAKKA_NANSIXIAN, None)
            }
            Self::Soothill => plain(one(&SOOTHILL), names::SOOTHILL, None),
            Self::Dingfubao => plain(one(&DINGFUBAO), names::DINGFUBAO, None),
            Self::Nanshan => plain(one(&NANSHAN), names::NANSHAN, None),
            Self::Dharmaraksa => plain(
                one(&DHARMARAKSA),
                names::DHARMARAKSA,
                Some(names::DHARMARAKSA_CREDIT),
            ),
            Self::Kangxi => plain(one(&KANGXI), names::KANGXI, None),
            Self::NtiTerms
            | Self::NtiNames
            | Self::Huilin
            | Self::FgsGlossary
            | Self::CnotesClassical
            | Self::Yupian
            | Self::Guangyun => return self.term_list(),
            Self::Models
            | Self::Qwen3
            | Self::Translator
            | Self::Translator1_7b
            | Self::Kokoro
            | Self::PrimeTts
            | Self::Recordings
            | Self::Fonts => return None,
        })
    }

    /// The term list this fetches to list; none for what is not one.
    const fn term_list(self) -> Option<Listed> {
        Some(match self {
            Self::NtiTerms => term(&NTI_TERMS, names::NTI_TERMS, names::NTI_CREDIT, Layout::Nti),
            Self::NtiNames => term(&NTI_NAMES, names::NTI_NAMES, names::NTI_CREDIT, Layout::Nti),
            Self::Huilin => term(&HUILIN, names::HUILIN, names::HUILIN_CREDIT, Layout::Nti),
            Self::FgsGlossary => term(
                &FGS_GLOSSARY,
                names::FGS_GLOSSARY,
                names::FGS_GLOSSARY_CREDIT,
                Layout::Nti,
            ),
            Self::CnotesClassical => term(
                &CNOTES,
                names::CNOTES,
                names::CNOTES_CREDIT,
                Layout::NtiLiterary,
            ),
            Self::Yupian => term(&YUPIAN, names::YUPIAN, names::YUPIAN_CREDIT, Layout::Yupian),
            Self::Guangyun => term(
                &GUANGYUN,
                names::GUANGYUN,
                names::GUANGYUN_CREDIT,
                Layout::Guangyun,
            ),
            _ => return None,
        })
    }
}

/// A dictionary read by the name of the file it is in.
const fn plain(
    files: &'static [manifest::File],
    name: &'static str,
    credit: Option<&'static str>,
) -> Listed {
    Listed {
        files,
        name,
        credit,
        layout: None,
    }
}

/// A term list, one file read by the layout its columns are in.
const fn term(
    file: &'static manifest::File,
    name: &'static str,
    credit: &'static str,
    layout: Layout,
) -> Listed {
    Listed {
        files: std::slice::from_ref(file),
        name,
        credit: Some(credit),
        layout: Some(layout),
    }
}

/// A dictionary a fetch lists, read from the file it downloads first: a
/// workbook, a `StarDict` set in its archive, or a term list.
#[derive(Debug, Clone, Copy)]
pub(super) struct Listed {
    /// What is downloaded, the dictionary first, then what is kept with it.
    pub(super) files: &'static [manifest::File],
    /// What it is listed as.
    pub(super) name: &'static str,
    /// Its credit, where its file gives none.
    pub(super) credit: Option<&'static str>,
    /// How its columns are read, for a file published as delimited text.
    pub(super) layout: Option<Layout>,
}
