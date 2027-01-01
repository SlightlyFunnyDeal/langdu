//! What a frontend's tests stand on: a fixture dictionary, books and clips
//! with a shape a test can recognise, and directories of the test's own.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use burn::tensor::wgpu::wgpu;

use crate::client::device::device_errored;
use crate::common::clip::Spoken;
use crate::dictionary::{Body, Builder, CEDICT, Dictionary, RunKind};
use crate::reader::{Book, Chapter, Reader};

/// What the voice a test stands in for speaks at.
pub const SAMPLE_RATE: u32 = 24_000;

/// What a voice would have handed over for one sentence, encoded the way
/// the synthesis thread encodes it.
///
/// # Panics
///
/// The codec refuses the samples, which a test's own would not be.
#[must_use]
pub fn fixture_spoken(samples: &[f32]) -> Spoken {
    Spoken::of(samples, SAMPLE_RATE).expect("the codec takes what a voice makes")
}

/// What a card running out is told to the app as: the driver's error,
/// handed to our handler for it.
pub fn the_device_runs_out() {
    device_errored(wgpu::Error::OutOfMemory {
        source: "the card is full".into(),
    });
}

/// A clip as a book would carry it - what an import deposits, and what
/// the cache stores. `mark` is what tells one apart from another, since
/// two clips of the same sound encode to the same bytes.
#[must_use]
pub fn fixture_clip(mark: i16) -> Vec<u8> {
    fixture_spoken(&fixture_tone(FIXTURE_SAMPLES, f32::from(mark)))
        .encoded()
        .to_vec()
}

/// A sound with a shape, so that a clip coming back as another clip or
/// as silence is something a test can see. Loud enough to be a sound and
/// quiet enough not to clip.
#[must_use]
pub fn fixture_tone(samples: usize, hz: f32) -> Vec<f32> {
    (0..samples)
        .map(|at| (at as f32 / SAMPLE_RATE as f32 * hz * std::f32::consts::TAU).sin() / 4.0)
        .collect()
}

/// Long enough that a fixture clip is a sound rather than an edge.
pub const FIXTURE_SAMPLES: usize = SAMPLE_RATE as usize / 10;

/// A book of `texts`, one chapter each, titled by their number.
#[must_use]
pub fn fixture_book(texts: &[&str]) -> Book {
    Book {
        title: "傾城之戀".to_owned(),
        chapters: texts
            .iter()
            .enumerate()
            .map(|(at, text)| {
                let mut chapter = Chapter::from_text((*text).to_owned());
                chapter.title = Some(format!("第{}章", at + 1));
                chapter
            })
            .collect(),
        ..Book::default()
    }
}

/// The dictionary the reader's own tests are written against.
const FIXTURE_CEDICT: &[u8] = include_bytes!("../../tests/fixtures/cedict-small.u8");

/// A reader over the committed fixture dictionary.
///
/// # Panics
///
/// The committed fixture does not parse.
#[must_use]
pub fn fixture_reader() -> Arc<Reader> {
    Arc::new(Reader::load(FIXTURE_CEDICT).expect("the fixture dictionary"))
}

/// What the shelved fixture's added dictionary is called.
pub const FIXTURE_ADDED: &str = "字詞小典";

/// A reader over the fixture dictionary and, after it, a small added one
/// holding 好 and 天氣 but not 今天, which is what switching between
/// dictionaries is tested against.
///
/// # Panics
///
/// The committed fixture does not parse.
#[must_use]
pub fn fixture_shelved_reader() -> Arc<Reader> {
    let cedict = Dictionary::from_cedict(FIXTURE_CEDICT, CEDICT).expect("the fixture dictionary");
    let added = fixture_added();
    Arc::new(Reader::gathered(0, true, [(0, cedict), (1, added)]).expect("CC-CEDICT arrived"))
}

/// The shelved fixture's added dictionary, holding 好 and 天氣.
///
/// # Panics
///
/// It holds no entry, which it always does.
#[must_use]
pub fn fixture_added() -> Dictionary {
    let mut added = Builder::new(FIXTURE_ADDED);
    for (headword, sense) in [
        ("好", "fine, said the added one"),
        ("天氣", "the sky, said the added one"),
    ] {
        let mut body = Body::new();
        body.push(RunKind::Plain, sense);
        added.push([headword], None, body).expect("it fits");
    }
    added.finish().expect("it holds entries").dictionary
}

/// A directory of this test binary's own, emptied first, so that what a
/// test writes is nobody else's and nothing is left behind.
#[must_use]
pub fn temp_dir(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("langdu-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    at
}

/// The half-written exports `dir` holds, whatever book each is of, in order
/// of name.
#[must_use]
pub fn partials_in(dir: &Path) -> Vec<String> {
    let mut held: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "part"))
        .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .collect();
    held.sort();
    held
}

/// Three of audio-cmn's recordings in a pack of their own, packed as
/// `scripts/pack-recordings.sh` packs them: 天氣's own recording (by its
/// Simplified name), and the syllables tian1 and qi4.
///
/// # Panics
///
/// The pack cannot be written where `temp_dir(name)` says.
#[must_use]
pub fn recordings_pack(name: &str) -> PathBuf {
    const CLIPS: [(&str, &[u8]); 3] = [
        (
            "hsk/cmn-天气.mp3",
            include_bytes!("../../tests/fixtures/recordings/cmn-天气.mp3"),
        ),
        (
            "syllabs/cmn-tian1.mp3",
            include_bytes!("../../tests/fixtures/recordings/cmn-tian1.mp3"),
        ),
        (
            "syllabs/cmn-qi4.mp3",
            include_bytes!("../../tests/fixtures/recordings/cmn-qi4.mp3"),
        ),
    ];
    pack_of(name, zip::CompressionMethod::Stored, &CLIPS)
}

/// A zip of `files`, each a name and its bytes, in a directory of the test's
/// own.
///
/// # Panics
///
/// It cannot be written where `temp_dir(name)` says.
#[must_use]
pub fn pack_of(name: &str, method: zip::CompressionMethod, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::create_dir_all(&dir).expect("a test's own directory can be made");
    let path = dir.join("pack.zip");
    let file = std::fs::File::create(&path).expect("the pack can be written");
    let mut pack = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(method);
    for (name, bytes) in files {
        pack.start_file(*name, options)
            .expect("an entry can be started");
        pack.write_all(bytes).expect("an entry can be written");
    }
    pack.finish().expect("the pack can be finished");
    path
}

/// A page of real prose: four sentences of the length a news article
/// runs to, among the short ones such a text also holds.
///
/// This is the shape that exhausted an 8GB card, reproduced rather than
/// quoted — the article that found it splits into nine sentences of
/// which four are 127 to 142 characters, and these are 125 to 130.
#[must_use]
pub fn long_page() -> Vec<String> {
    [
    "今天早上出門的時候天氣還算晴朗，走到街角卻忽然下起雨來，我沒有帶傘只好躲進旁邊的咖啡店裡，點了一杯熱茶坐在窗邊看著外面的行人匆匆忙忙地跑過，心裡想著這場雨大概要下很久，不如就在這裡把手上這本書讀完再走，反正今天原本也沒有什麼非做不可的事情，晚一點回家也不要緊。",
    "這座城市的老街區保留了許多日治時期留下來的建築，紅磚的牆面和木造的窗框在陽光下顯得格外溫暖，每到週末就有很多年輕人拿著相機在巷子裡走來走去，尋找那些被時間遺忘的角落，而住在這裡幾十年的老人家則坐在門口的板凳上，看著這一切慢慢地改變，臉上沒有什麼表情。",
    "學習一種語言最困難的地方並不是背誦單字或者記住文法規則，而是要理解那些藏在字面底下的文化和習慣，同樣一句話在不同的場合說出來可能有完全不同的意思，這需要長時間的接觸和大量的閱讀才能慢慢培養出來，沒有任何捷徑可以走，也沒有辦法一次就學會，只能一天一天累積。",
    "昨天晚上我做了一個很奇怪的夢，夢裡我回到了小時候住過的那間房子，院子裡的樹還在，牆上的鐘也還走著，可是屋子裡一個人也沒有，我一間一間房間找過去，最後在廚房的桌子上看見一張紙條，上面寫著幾個字，但是我怎麼看都看不清楚，醒來以後還記得那種感覺，心裡有點難過。",
    "今天天氣很好。",
    "你好世界。",
    "我們去公園走走。",
    "這本書很有意思。"
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Sets when `file` was last written to `when`.
///
/// # Panics
///
/// The file is not there to be written.
pub fn set_time(file: &Path, when: SystemTime) {
    let file = std::fs::File::options().write(true).open(file);
    file.and_then(|file| file.set_modified(when))
        .expect("a time set");
}

/// A PNG of `width` by `height` pixels, all one colour.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb([200, 80, 40]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("a PNG");
    bytes.into_inner()
}
