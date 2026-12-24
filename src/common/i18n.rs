//! Which language the frontends speak, and the catalogue they speak from.
//!
//! The catalogue is YAML per locale under `assets/locales/`, one directory
//! per part of the app, compiled in once at the crate's root. English
//! is the base and the fallback; Traditional Chinese is the first
//! translation. Which one is spoken is one setting for the whole process,
//! chosen once by the frontend from what its platform says.

/// A language the catalogue has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    /// English, the base every key is written in first.
    En,
    /// Traditional Chinese.
    ZhHant,
}

impl Locale {
    /// What the catalogue's files are named by.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhHant => "zh-Hant",
        }
    }

    /// The locale a platform's tag asks for: a BCP-47 tag (`zh-TW`) or a
    /// POSIX one (`zh_TW.UTF-8`).
    ///
    /// Any Chinese reads Traditional, Simplified included, until a
    /// Simplified catalogue exists: closer for its reader than English, in
    /// a reader of Chinese. Anything else reads English.
    #[must_use]
    pub fn from_tag(tag: &str) -> Self {
        let language = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
        if language.eq_ignore_ascii_case("zh") {
            Self::ZhHant
        } else {
            Self::En
        }
    }
}

/// Speaks `locale` from now on, everywhere in the process.
pub fn set(locale: Locale) {
    rust_i18n::set_locale(locale.code());
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn any_chinese_reads_traditional_and_anything_else_english() {
        for tag in [
            "zh-TW",
            "zh-Hant",
            "zh_TW.UTF-8",
            "zh-HK",
            "zh-CN",
            "zh-Hans",
            "zh",
        ] {
            assert_eq!(Locale::from_tag(tag), Locale::ZhHant, "{tag}");
        }
        for tag in ["en-US", "en_US.UTF-8", "fr", "C", "POSIX", ""] {
            assert_eq!(Locale::from_tag(tag), Locale::En, "{tag}");
        }
    }
}
