//! What the page shows before there is anything to read: the ways in, and
//! whether what a reading needs is there.

use crate::common::command::{book, find, other, words};
use std::borrow::Cow;
use std::path::PathBuf;

use crate::client::fetch::Fetchable;
use crate::client::files;
use crate::client::voice::Checkpoints;
use bevy_ecs::prelude::Resource;
use plurimus::ratatui_core::text::{Line, Text};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::widget::UiWidget;
use rust_i18n::t;

use crate::ui::book::pieces::{Pieces, called};
use crate::ui::chrome::keys::Keys;
use crate::ui::text::{byte_size, display_width, padded};

/// The ways in the welcome names, each by its key: a command this build
/// has, and what the welcome calls it.
fn ways_in() -> Vec<(&'static str, Cow<'static, str>)> {
    let mut ways = vec![
        (book::BOOK_OPEN.name, t!("welcome.open")),
        (book::PAGE_OPEN.name, t!("welcome.page")),
        (book::PASTE_OPEN.name, t!("welcome.paste")),
        (book::CLIPBOARD_OPEN.name, t!("welcome.clipboard")),
        (book::RECENT_OPEN.name, t!("welcome.recent")),
        (other::DICTIONARIES_OPEN.name, t!("welcome.dictionaries")),
    ];
    ways.retain(|(command, _)| find(command).is_some());
    ways
}

/// Rows above the first way in: a blank, the title, and a blank.
pub const WAYS_IN_TOP: usize = 3;

/// The command of the way in drawn `row` rows down the welcome, or the one
/// that fetches the voice on the voice's row, which a click there runs.
#[must_use]
pub fn way_in_at(row: usize, equipment: &Equipment) -> Option<&'static str> {
    let index = row.checked_sub(WAYS_IN_TOP)?;
    let ways_in = ways_in();
    if index == ways_in.len() + 1 {
        return equipment.voice.lacking().map(|_| other::FETCH.name);
    }
    ways_in.get(index).map(|(command, _)| *command)
}

/// Cells between a piece's name, its mark and its path.
const GAP: &str = "  ";

/// What is there when it is, and what is not.
const PRESENT: &str = "✓";
const ABSENT: &str = "✗";

/// One thing a reading needs, where it is looked for, and what fetches it
/// there.
#[derive(Debug, Clone)]
pub struct Piece {
    /// Where the session looked for it.
    pub path: PathBuf,
    /// Whether it was there.
    pub is_present: bool,
    /// What fetches it to that path; none where no fetch lands there.
    pub fetch: Option<Fetchable>,
}

impl Piece {
    /// The voice `checkpoints` read from, there if its weights are.
    #[must_use]
    pub fn voice(checkpoints: &Checkpoints) -> Self {
        Self {
            path: checkpoints.models.clone(),
            is_present: checkpoints.voice.is_fetched_in(&checkpoints.models),
            fetch: checkpoints.voice.fetched_into(&checkpoints.models),
        }
    }

    /// What would fetch it, where it is not there and something would.
    #[must_use]
    pub fn lacking(&self) -> Option<Fetchable> {
        self.fetch.filter(|_| !self.is_present)
    }
}

/// What the session was started with, as the welcome reports it.
#[derive(Debug, Clone, Resource)]
pub struct Equipment {
    /// The voice that reads aloud.
    pub voice: Piece,
    /// The model that translates.
    pub translator: Piece,
}

impl Equipment {
    /// Whether either is missing where a fetch would bring it, which is
    /// what the welcome follows a download for.
    #[must_use]
    pub fn lacks_any(&self) -> bool {
        self.voice.lacking().or(self.translator.lacking()).is_some()
    }
}

/// The welcome, as the page draws it.
#[must_use]
pub fn welcome(equipment: &Equipment, pieces: &Pieces, keys: &Keys) -> UiWidget {
    let voice = &equipment.voice;
    let translator = &equipment.translator;
    let fetch_voice = |what| {
        let size = byte_size(pieces.bytes_missing(what));
        let offer = t!("welcome.download", name = called(what), size = size);
        format!("{}{GAP}{offer}", keys.named_for(other::FETCH.name))
    };
    let fetch_later = |_| t!("welcome.translator-later").into_owned();
    let mut named = vec![
        (t!("welcome.voice"), standing(voice, pieces, fetch_voice)),
        (
            t!("welcome.translator"),
            standing(translator, pieces, fetch_later),
        ),
    ];
    if find(words::TRANSLATE_CHAPTER.name).is_none() {
        named.pop();
    }
    let widest = named
        .iter()
        .map(|(name, _)| display_width(name))
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        Line::default(),
        Line::raw(t!("welcome.title")).centered(),
        Line::default(),
    ];
    debug_assert_eq!(lines.len(), WAYS_IN_TOP);
    lines.extend(ways_in().into_iter().map(|(command, said)| {
        let key = keys.key_for(command).unwrap_or_default();
        Line::raw(format!("{key}{GAP}{said}"))
    }));
    lines.push(Line::default());
    lines.extend(
        named
            .iter()
            .map(|(name, said)| Line::raw(format!("{}{GAP}{said}", padded(name, widest)))),
    );
    UiWidget::new(Paragraph::new(Text::from(lines)))
}

/// Where `piece` stands: its path where it is there or nothing would fetch
/// it, how far it has got while it is being fetched, and otherwise what
/// `offer` says of the fetch that would bring it.
fn standing(piece: &Piece, pieces: &Pieces, offer: impl Fn(Fetchable) -> String) -> String {
    if piece.is_present {
        return format!("{PRESENT}{GAP}{}", files::called(&piece.path));
    }
    let said = match piece.fetch.map(|what| (what, pieces.underway(what))) {
        None => piece.path.display().to_string(),
        Some((what, None)) => offer(what),
        Some((what, Some(underway))) => t!(
            "welcome.arriving",
            name = called(what),
            progress = underway.label()
        )
        .into_owned(),
    };
    format!("{ABSENT}{GAP}{said}")
}

#[cfg(test)]
mod tests {
    use super::{WAYS_IN_TOP, ways_in};
    use crate::client::fetch::Fetchable;
    use crate::ui::app::Session;
    use crate::ui::chrome::layout::Slot;
    use crate::ui::test_harness::{
        arriving, fixture_session, headless_session_app, is_asking, line_with, placed_at, settle,
    };
    use plurimus::testing::click;
    use plurimus::testing::{character, composed_frame, press_key};

    /// A session whose voice is not there.
    fn voiceless() -> Session {
        let mut session = fixture_session(None);
        session.equipment.voice.is_present = false;
        session
    }

    /// The row of the welcome that names `piece`.
    /// The voice missing is offered by its key, with what it would take;
    /// what is there is said to be, with nothing to do about it.
    #[test]
    fn it_offers_the_voice_that_is_missing() {
        let mut app = headless_session_app(None, voiceless());
        let frame = composed_frame(&app);

        let voice = line_with(&frame, "聲 音");
        assert!(voice.contains("✗  f  下 載  Qwen3， 2.5 GB"), "{frame}");
        let translator = line_with(&frame, "翻 譯");
        assert!(translator.contains("✓  models/qwen3-0.6b"), "{frame}");
        assert!(
            !frame.contains("字 典"),
            "the dictionary is built in: {frame}"
        );

        press_key(&mut app, character('f'));
        settle(&mut app);
        assert!(is_asking(&app));
    }

    /// The row follows the voice in, and then says it is there.
    #[test]
    fn it_says_how_far_the_voice_has_got() {
        let mut app = headless_session_app(None, voiceless());
        press_key(&mut app, character('f'));
        let double = arriving(&mut app, 42);
        assert_eq!(double.what, Fetchable::Qwen3);

        let frame = composed_frame(&app);
        assert!(
            line_with(&frame, "聲 音").contains("Qwen3， 42%"),
            "{frame}"
        );
    }

    /// A click on the voice's row asks as its key does, and one on the
    /// translator's asks for nothing.
    #[test]
    fn a_click_on_the_missing_voice_asks_for_it() {
        let mut session = voiceless();
        session.equipment.translator.is_present = false;
        let mut app = headless_session_app(None, session);
        let page = placed_at(&app, Slot::Page);
        let voice = page.y + (WAYS_IN_TOP + ways_in().len() + 1) as u16;

        click(&mut app, page.x + 2, voice + 1);
        settle(&mut app);
        assert!(!is_asking(&app), "the translator waits for the English");
        let frame = composed_frame(&app);
        assert!(
            line_with(&frame, "翻 譯").contains("首 次 開 啟"),
            "{frame}"
        );

        click(&mut app, page.x + 2, voice);
        settle(&mut app);
        assert!(is_asking(&app));
    }

    /// A voice looked for where no fetch lands is said to be missing from
    /// there, with nothing offered.
    #[test]
    fn a_voice_no_fetch_would_bring_is_not_offered() {
        let mut session = voiceless();
        session.equipment.voice.path = "deep/".repeat(30).into();
        session.equipment.voice.fetch = None;
        let app = headless_session_app(None, session);
        let frame = composed_frame(&app);

        assert!(
            line_with(&frame, "聲 音").contains("✗  deep/deep"),
            "{frame}"
        );
    }

    /// The ways in are named by the keys bound to them.
    #[test]
    fn it_names_the_key_of_every_way_in() {
        let app = headless_session_app(None, fixture_session(None));
        let frame = composed_frame(&app);

        for way in [
            "o  開 啟 檔 案",
            "u  以 網 址",
            "P  貼 上",
            "r  讀 過 的 書",
        ] {
            assert!(frame.contains(way), "{way}: {frame}");
        }
        assert!(!frame.contains("尚 無 文 字"), "{frame}");
    }
}
