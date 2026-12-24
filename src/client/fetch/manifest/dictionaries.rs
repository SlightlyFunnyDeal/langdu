//! The dictionaries `langdu fetch` downloads: the ministry's, the
//! `StarDict`s, and the term lists published as delimited text.

use super::File;

// The Ministry of Education's licence site, where each dictionary's release
// is a dated file that stays listed after the next, so a pin holds.
macro_rules! moe {
    ($($part:literal),+) => {
        concat!(
            "https://language.moe.gov.tw/001/Upload/Files/site_content/M0001/respub/",
            $($part),+
        )
    };
}

/// Where the ministry's dictionaries and their usage notes are kept.
const MOE_DIR: &str = "data/moe";

/// The ministry's dictionary `$file` and the usage notes `$notes` its
/// licence asks to be kept with it, each pinned by its checksum: a release
/// is a new name, so a pin holds until the manifest names the next.
macro_rules! moe_dictionary {
    (
        $file:literal, $file_bytes:literal, $file_sha256:literal,
        $notes:literal, $notes_bytes:literal, $notes_sha256:literal
    ) => {
        [
            File {
                url: moe!("download/", $file),
                dir: MOE_DIR,
                name: $file,
                bytes: $file_bytes,
                sha256: Some($file_sha256),
            },
            File {
                url: moe!($notes),
                dir: MOE_DIR,
                name: $notes,
                bytes: $notes_bytes,
                sha256: Some($notes_sha256),
            },
        ]
    };
}

/// 《國語辭典簡編本》, CC BY-ND 3.0 TW, and its usage notes.
pub const MOE_CONCISED: [File; 2] = moe_dictionary!(
    "dict_concised_2014_20260929.zip",
    6_940_153,
    "5bab99dac44ad7a6ccdcf481e770e8aca05ede7445c4cc25b8199e0e5df64cf2",
    "conciseddict_10312.odt",
    47_633,
    "2c9e77ebdd0f4b6d5482d9fff9816a8c432a94af985df44c706ab2c0ec0a9240"
);
/// 《重編國語辭典修訂本》, CC BY-ND 3.0 TW, and its usage notes.
pub const MOE_REVISED: [File; 2] = moe_dictionary!(
    "dict_revised_2015_20260929.zip",
    30_615_676,
    "65a24fff76d0fbfa078541f39761bb9f302bdf7ad6bb48be4ce1052d1b49f609",
    "reviseddict_10312.odt",
    46_611,
    "ea1086d297ac5a7a795246f088cc49fd950f816ea508ed903fee936c4f8718ef"
);
/// 《成語典》, CC BY-ND 3.0 TW, and its usage notes.
pub const MOE_IDIOMS: [File; 2] = moe_dictionary!(
    "dict_idioms_2020_20260929.zip",
    5_337_208,
    "33dc230ceb126cccfe3dc6e17e3b38b99618b8d6c6ff85ee911493065dc2850e",
    "idiomsdict_10409.odt",
    46_289,
    "9147c0abd70dbbb83d2cae1eab74ec56a7137e48b067c3df67eea293dae411c9"
);

// Dharma Drum's glossaries, whose files change in place, so each is pinned by
// its checksum. 丁福保's StarDict is on the legacy page, no longer updated.
macro_rules! dila {
    ($file:literal) => {
        concat!("https://glossaries.dila.edu.tw/data/", $file)
    };
}

/// A dictionary's file at `$url`, `$bytes` long, kept as `$file` in
/// `data/$kind/$dir` and pinned by `$sha256`.
macro_rules! pinned {
    ($kind:literal, $url:expr, $dir:literal, $file:literal, $bytes:literal, $sha256:literal) => {
        File {
            url: $url,
            dir: concat!("data/", $kind, "/", $dir),
            name: $file,
            bytes: $bytes,
            sha256: Some($sha256),
        }
    };
}

/// 《臺灣台語常用詞辭典》, CC BY-ND 3.0 TW, as the workbook its site writes
/// again each night: no checksum holds past a day, so none is pinned.
pub const MOE_TAIGI: File = File {
    url: "https://sutian.moe.edu.tw/media/senn/ods/kautian.ods",
    dir: "data/moe/taigi",
    name: "kautian.ods",
    bytes: 4_473_845,
    sha256: None,
};

/// 《臺灣客語辭典》, CC BY-ND 3.0 TW: the file of the dialect whose name is
/// `$dialect` once percent-encoded, as `客語資源下載/本辭典的文字/` and
/// `詞條詞目文字` are here. The files change in place, so each is pinned.
macro_rules! hakka {
    ($dialect:literal, $file:literal, $bytes:literal, $sha256:literal) => {
        pinned!(
            "moe",
            concat!(
                "https://hakkadict.moe.edu.tw/static/resource/%E5%AE%A2%E8%AA%9E%E8%B3%87%E6%BA%90%E4%B8%8B%E8%BC%89/%E6%9C%AC%E8%BE%AD%E5%85%B8%E7%9A%84%E6%96%87%E5%AD%97/",
                $dialect,
                "%E8%A9%9E%E6%A2%9D%E8%A9%9E%E7%9B%AE%E6%96%87%E5%AD%97.ods"
            ),
            "hakka",
            $file,
            $bytes,
            $sha256
        )
    };
}

/// 《臺灣客語辭典》's 四縣腔.
pub const MOE_HAKKA_SIXIAN: File = hakka!(
    "%E5%9B%9B%E7%B8%A3%E8%85%94",
    "sixian.ods",
    2_510_394,
    "0bd70cc35775fada60c2ec134b3179917728e77567af181a22f29347f26083bd"
);
/// 《臺灣客語辭典》's 海陸腔.
pub const MOE_HAKKA_HAILU: File = hakka!(
    "%E6%B5%B7%E9%99%B8%E8%85%94",
    "hailu.ods",
    2_515_365,
    "c80b526bb1ca4deed82e6494d3a86594e9980d4a00e2420fe6194e56e84874e9"
);
/// 《臺灣客語辭典》's 大埔腔.
pub const MOE_HAKKA_DAPU: File = hakka!(
    "%E5%A4%A7%E5%9F%94%E8%85%94",
    "dapu.ods",
    2_386_107,
    "3f485900e79119f095008f619359de3a1c2753ac3301c2fab9b39613eb0ee0f6"
);
/// 《臺灣客語辭典》's 饒平腔.
pub const MOE_HAKKA_RAOPING: File = hakka!(
    "%E9%A5%92%E5%B9%B3%E8%85%94",
    "raoping.ods",
    2_648_007,
    "a71dfe9da7133e17ada3d157312f303388a9e169d85f3b701877c97fbca4eba4"
);
/// 《臺灣客語辭典》's 詔安腔.
pub const MOE_HAKKA_ZHAOAN: File = hakka!(
    "%E8%A9%94%E5%AE%89%E8%85%94",
    "zhaoan.ods",
    2_243_425,
    "5837165350bc1c9c962b088eb7c7ffeea68d4fbdc604e1eab64f5a98b16f6d0f"
);
/// 《臺灣客語辭典》's 南四縣腔.
pub const MOE_HAKKA_NANSIXIAN: File = hakka!(
    "%E5%8D%97%E5%9B%9B%E7%B8%A3%E8%85%94",
    "nansixian.ods",
    2_427_829,
    "27bb395e52b62cbc53573cf06b5d49c61fa5a2a33cba88d563d3c567fd89455b"
);

/// Soothill and Hodous's _A Dictionary of Chinese Buddhist Terms_, DILA's
/// edition: public-domain text under DILA's CC BY-SA 3.0.
pub const SOOTHILL: File = pinned!(
    "stardict",
    dila!("stardict-soothill-hodous.dila.zip"),
    "soothill",
    "stardict-soothill-hodous.dila.zip",
    1_143_982,
    "21075a89da5dde31a2600ff52be32475f88e340a723cf511ed3170c2430e4166"
);
/// 丁福保《佛學大辭典》, public-domain text, DILA's 2009 `StarDict`.
pub const DINGFUBAO: File = pinned!(
    "stardict",
    "https://buddhistinformatics.dila.edu.tw/glossaries/files/stardict-dingfubao.ddbc.zip",
    "dingfubao",
    "stardict-dingfubao.ddbc.zip",
    4_262_939,
    "2cd0f383f7acbfcda698d668f0aa74b479be502abee8a8cc29c526752ff1f541"
);
/// 《南山律學辭典》, under DILA's CC BY-SA 3.0 by 西蓮淨苑's authorisation.
pub const NANSHAN: File = pinned!(
    "stardict",
    dila!("stardict-nanshanlu.dila.zip"),
    "nanshan",
    "stardict-nanshanlu.dila.zip",
    1_573_910,
    "1cc8fcdc24d03985d43d491aae801c17f58a963fd7f3a07d69b54a131c4e0251"
);
/// Karashima's glossary of Dharmarakṣa's Lotus Sūtra, CC BY-SA 3.0.
pub const DHARMARAKSA: File = pinned!(
    "stardict",
    dila!("stardict-dharmaraksa.dila.zip"),
    "dharmaraksa",
    "stardict-dharmaraksa.dila.zip",
    681_164,
    "5f84d4be6e838e758d2c2cde8a55bd3852f2527eb476abc29f959893911d4c28"
);
/// 《康熙字典》, Simon Wiles's `StarDict`, under a CC0 waiver.
pub const KANGXI: File = pinned!(
    "stardict",
    "https://simonwiles.net/files/kangxi-zidian/stardict-kangxizidian.tar.bz2",
    "kangxi",
    "stardict-kangxizidian.tar.bz2",
    5_884_722,
    "118961575d7b356bdab7201e72419f41221da8ea45551200654e601a8a94fda0"
);

// Dictionaries published as delimited text in a GitHub repository, each read
// at a commit and pinned by its checksum.
macro_rules! github {
    ($repo:literal, $commit:literal, $path:expr) => {
        concat!(
            "https://raw.githubusercontent.com/",
            $repo,
            "/",
            $commit,
            "/",
            $path
        )
    };
}

/// NTI Reader's dictionary files, at one commit.
macro_rules! nti {
    ($file:literal) => {
        github!(
            "alexamies/buddhist-dictionary",
            "66a11e57310341835b07d8997876808fbc2e56a3",
            concat!("data/dictionary/", $file)
        )
    };
}

/// NTI Reader's Buddhist terminology, CC BY-SA 3.0, 佛光山.
pub const NTI_TERMS: File = pinned!(
    "terms",
    nti!("buddhist_terminology.txt"),
    "nti-terms",
    "buddhist_terminology.txt",
    3_883_533,
    "f696415ecba590d435fd4366cbf4bb8ebccbc713669cf2f21f5a8f3ec8de28ac"
);
/// NTI Reader's Buddhist names of people and places, CC BY-SA 3.0, 佛光山.
pub const NTI_NAMES: File = pinned!(
    "terms",
    nti!("buddhist_named_entities.txt"),
    "nti-names",
    "buddhist_named_entities.txt",
    2_310_198,
    "513aa45252c829579a142790c8080efd34d52620b2632c0a675eabac05a9123b"
);
/// 慧琳《一切經音義》 as NTI Reader glosses it, CC BY-SA 3.0, 佛光山.
pub const HUILIN: File = pinned!(
    "terms",
    nti!("huilin.tsv"),
    "huilin",
    "huilin.tsv",
    9_437_580,
    "1a94d87c081a0af1daa9114dea8541373ef2cb04e249758ec30835ace7072306"
);
/// 佛光山's glossary of Humanistic Buddhism, in NTI Reader's columns.
pub const FGS_GLOSSARY: File = pinned!(
    "terms",
    nti!("fgs_mwe.txt"),
    "fgs-glossary",
    "fgs_mwe.txt",
    1_133_610,
    "42861ef85baa51374bd7568b2a30ffcae03c9accbc0df92e0e8eeb9bedeed0f3"
);
/// Chinese Notes' dictionary, CC BY-SA 3.0, 佛光山; its literary rows are
/// read.
pub const CNOTES: File = pinned!(
    "terms",
    github!(
        "alexamies/chinesenotes.com",
        "165b261a2a42540b7b4aaec60859e75e6a9e72de",
        "data/cnotes_zh_en_dict.tsv"
    ),
    "cnotes-classical",
    "cnotes_zh_en_dict.tsv",
    25_733_240,
    "00ec16f7fb110798e497e23021c3101cc454f7a271a3b962e4058820dd033a2d"
);
/// HDIC's 宋本玉篇, CC BY-SA 4.0.
pub const YUPIAN: File = pinned!(
    "terms",
    github!(
        "shikeda/HDIC",
        "08f626886368dfb47fea9fe3be6bc6a593159d84",
        "SYP.tsv"
    ),
    "yupian",
    "SYP.tsv",
    1_507_210,
    "7a3ede1e47c7b903692919f9db198ffc1db96f8b490cc909feeea4647025a5c3"
);
/// nk2028's 廣韻, under CC0; its path is `韻書/廣韻.csv`, percent-encoded.
pub const GUANGYUN: File = pinned!(
    "terms",
    github!(
        "nk2028/tshet-uinh-data",
        "21585e22c8a730ca2fd175112f4d18e16d5ce578",
        "%E9%9F%BB%E6%9B%B8/%E5%BB%A3%E9%9F%BB.csv"
    ),
    "guangyun",
    "guangyun.csv",
    1_640_287,
    "f2b66197355d4fbff0776ab34e4aece817363b00446fbcf08e2f1677a7ac0c5f"
);

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::client::fetch::Fetchable;
    use crate::client::fetch::manifest::tests::is_digest;

    /// Each of the ministry's dictionaries is a dated zip from its download
    /// folder, kept beside the usage notes its licence asks to go with it,
    /// and is what a fetch of it puts on the shelf. Both are pinned.
    #[test]
    fn the_ministrys_dictionaries_land_beside_their_notes() {
        let fetched = [
            (MOE_CONCISED, Fetchable::MoeConcised),
            (MOE_REVISED, Fetchable::MoeRevised),
            (MOE_IDIOMS, Fetchable::MoeIdioms),
        ];
        for ([dictionary, notes], what) in fetched {
            assert!(is_digest(dictionary.sha256) && is_digest(notes.sha256));
            assert_eq!(dictionary.dir, notes.dir);
            assert!(
                dictionary
                    .url
                    .ends_with(&format!("/download/{}", dictionary.name))
            );
            assert!(notes.url.ends_with(notes.name));
            let fetched = what.dictionary().and_then(|listed| listed.files.first());
            let fetched = fetched.map(|fetched| fetched.under(Path::new("")));
            assert_eq!(fetched, Some(dictionary.under(Path::new(""))));
        }
    }

    /// The Taiwanese dictionary is fetched unpinned. Each Hakka file is pinned, and is the file of the dialect it
    /// is listed as, whose name its address spells percent-encoded.
    #[test]
    fn the_ministrys_workbooks_are_the_dialects_they_are_listed_as() {
        let taigi = Fetchable::MoeTaigi.dictionary().expect("a dictionary");
        assert!(MOE_TAIGI.sha256.is_none());
        assert_eq!(taigi.files[0].url, MOE_TAIGI.url);
        assert_eq!(
            MOE_TAIGI.under(Path::new("")),
            Path::new("data/moe/taigi/kautian.ods")
        );
        let hakka = [
            (MOE_HAKKA_SIXIAN, Fetchable::MoeHakkaSixian, "四縣腔"),
            (MOE_HAKKA_HAILU, Fetchable::MoeHakkaHailu, "海陸腔"),
            (MOE_HAKKA_DAPU, Fetchable::MoeHakkaDapu, "大埔腔"),
            (MOE_HAKKA_RAOPING, Fetchable::MoeHakkaRaoping, "饒平腔"),
            (MOE_HAKKA_ZHAOAN, Fetchable::MoeHakkaZhaoan, "詔安腔"),
            (
                MOE_HAKKA_NANSIXIAN,
                Fetchable::MoeHakkaNansixian,
                "南四縣腔",
            ),
        ];
        for (file, what, dialect) in hakka {
            let listed = what.dictionary().expect("a dictionary");
            assert_eq!(listed.name, format!("臺灣客語辭典（{dialect}）"));
            assert_eq!(listed.files[0].url, file.url);
            assert!(is_digest(file.sha256) && file.dir == "data/moe/hakka");
            let spelled: Vec<String> = (dialect.bytes())
                .map(|byte| format!("%{byte:02X}"))
                .collect();
            let spelled = spelled.concat();
            let (folder, name) = file.url.rsplit_once('/').expect("a path");
            assert!(
                name.starts_with(&spelled) && folder.ends_with("%E5%AD%97"),
                "{name}"
            );
            assert!(what.name().ends_with(file.name.trim_end_matches(".ods")));
        }
    }

    /// Each `StarDict` is pinned, kept in a folder of its own under
    /// `data/stardict/`, and listed under the name its fetch gives it.
    #[test]
    fn the_stardicts_are_pinned_and_named() {
        let fetched = [
            (Fetchable::Soothill, SOOTHILL),
            (Fetchable::Dingfubao, DINGFUBAO),
            (Fetchable::Nanshan, NANSHAN),
            (Fetchable::Dharmaraksa, DHARMARAKSA),
            (Fetchable::Kangxi, KANGXI),
        ];
        for (what, file) in fetched {
            assert!(is_digest(file.sha256), "{what:?}");
            assert_eq!(file.dir, format!("data/stardict/{}", what.name()));
            assert!(what.dictionary_name().is_some(), "{what:?}");
        }
        let karashima = Fetchable::Dharmaraksa
            .dictionary()
            .and_then(|listed| listed.credit);
        assert!(karashima.is_some_and(|credit| credit.contains("Karashima")));
    }

    /// Each term list is pinned at a commit, kept in a folder of its own
    /// under `data/terms/`, and named, credited and read by a layout.
    #[test]
    fn the_term_lists_are_pinned_named_and_laid_out() {
        let fetched = [
            (Fetchable::NtiTerms, NTI_TERMS),
            (Fetchable::NtiNames, NTI_NAMES),
            (Fetchable::Huilin, HUILIN),
            (Fetchable::FgsGlossary, FGS_GLOSSARY),
            (Fetchable::CnotesClassical, CNOTES),
            (Fetchable::Yupian, YUPIAN),
            (Fetchable::Guangyun, GUANGYUN),
        ];
        for (what, file) in fetched {
            assert!(is_digest(file.sha256), "{what:?}");
            assert_eq!(file.dir, format!("data/terms/{}", what.name()));
            assert!(
                file.url.starts_with("https://raw.githubusercontent.com/"),
                "{what:?}"
            );
            let commit = file.url.split('/').nth(5).unwrap_or_default();
            assert_eq!(commit.len(), 40, "{what:?} is read at a commit");
            let listed = what.dictionary().expect("a dictionary");
            assert!(listed.credit.is_some(), "{what:?}");
            assert!(listed.layout.is_some(), "{what:?}");
        }
        assert!(
            Fetchable::Kangxi
                .dictionary()
                .and_then(|listed| listed.layout)
                .is_none()
        );
    }
}
