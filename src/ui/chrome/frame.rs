//! The border every view is drawn inside, its head naming what is open at
//! its left, and at its right the place in it and the voice's badge.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Ref, Res, With, Without};
use bevy_ui::{Node, PositionType, Val};
use jiff::civil::Date;
use jiff::fmt::strtime;
use jiff::{Timestamp, ZonedDateTime};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_widgets::block::Block;
use plurimus::ratatui_widgets::borders::BorderType;
use plurimus::widget::{TerminalWidget, UiArea, UiWidget};
use rust_i18n::t;

use crate::common::naming::chapter_beside;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::layout::{Slot, draw_in, fixed, placed, placement};
use crate::ui::chrome::overlay::blank;
use crate::ui::chrome::status::Status;
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::text::{clipped_middle, display_width};
use crate::ui::voice::speech::{Speech, VoiceState};
use crate::ui::voice::transport::Transport;

/// Drawn at the head's right while the voice is working.
const BADGE: &str = "●";

/// What stands between the book's title and the chapter's, and the site
/// and the day before them.
const TITLE_SEPARATOR: &str = " · ";

/// How long the day at the start of a time of publication is: `2026-12-02`.
const DATE_LEN: usize = 10;

/// The cell either side of what the head says.
const TITLE_GAP: &str = " ";

/// The cells the head's corners take, and the rule kept after each.
const HEAD_ENDS: u16 = 4;

/// The cells past the place at the head's right: the corner, and the
/// badge's three, kept whether it shows or not so the place never moves.
const PLACE_END: u16 = 4;

/// The least the title is given before the place beside it says less.
const TITLE_LEAST: u16 = 10;

/// Where the reading is, at the head's right: on the border's own row,
/// which no node of the frame's lays out.
#[derive(Component, Debug)]
pub struct HeadPlace;

/// Spawns the place under `root`, over the frame's head.
pub fn spawn_head(commands: &mut Commands, root: Entity) {
    commands.spawn((
        HeadPlace,
        UiWidget::default(),
        placed(),
        Node {
            position_type: PositionType::Absolute,
            top: Val::ZERO,
            right: Val::Em(f32::from(PLACE_END)),
            height: Val::Rem(1.0),
            ..Node::default()
        },
        ChildOf(root),
    ));
}

/// The place's parts, which the head is drawn around.
type Place<'w, 's> =
    Query<'w, 's, (&'static mut UiWidget, &'static mut Node), (With<HeadPlace>, Without<Slot>)>;

/// Draws the frame in the theme, its head the title cut to the room the
/// place and the badge leave it, the badge while the voice is working. A
/// narrow head says less of the place.
pub fn show_frame(
    (opened, status): (Res<Opened>, Status),
    voice: (Res<Speech>, Res<Transport>),
    look: Look,
    (areas, mut slots): (Query<(&Slot, Ref<UiArea>)>, Query<(&Slot, &mut UiWidget)>),
    mut place: Place,
) {
    let (speech, transport) = voice;
    let Some(area) = placement(&areas, Slot::Frame) else {
        return;
    };
    let is_moved = status.is_changed() || look.is_changed();
    if !is_moved && !speech.is_changed() && !transport.is_changed() && !area.is_changed() {
        return;
    }
    let is_working = matches!(speech.state(), VoiceState::Loading)
        || !speech.is_idle()
        || transport.is_reading();
    let theme = look.theme();
    let badge = is_working.then(|| {
        Line::from(vec![
            Span::raw(TITLE_GAP),
            Span::styled(BADGE, theme.badge),
            Span::raw(TITLE_GAP),
        ])
    });
    let width = fixed(*area).width;
    let places = status.places();
    let said = fitting(width, &places);
    show_place(&mut place, said, &theme);
    let room = title_room(width, said);
    let mut frame = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.border);
    let title = clipped_middle(&titled(&opened, &ZonedDateTime::now()), room);
    if !title.is_empty() {
        frame = frame.title_top(Line::from(vec![
            Span::raw(TITLE_GAP),
            Span::styled(title, theme.book_title),
            Span::raw(TITLE_GAP),
        ]));
    }
    if let Some(badge) = badge {
        frame = frame.title_top(badge.right_aligned());
    }
    draw_in(&mut slots, Slot::Frame, UiWidget::new(frame));
}

/// The longest of `places` that leaves the title its least in a head `width`
/// cells wide, or the last.
fn fitting(width: u16, places: &[String; 3]) -> &str {
    let [.., shortest] = places;
    (places.iter())
        .find(|said| title_room(width, said) >= TITLE_LEAST)
        .unwrap_or(shortest)
}

/// What a head `width` cells wide leaves the title beside the place `said`.
fn title_room(width: u16, said: &str) -> u16 {
    width
        .saturating_sub(place_width(said))
        .saturating_sub(PLACE_END + HEAD_ENDS + 2 * display_width(TITLE_GAP))
}

/// How wide `said` is drawn as the place: nothing, or itself and the cell
/// either side of it.
fn place_width(said: &str) -> u16 {
    match display_width(said) {
        0 => 0,
        width => width + 2 * display_width(TITLE_GAP),
    }
}

/// Draws `said` as the place, as wide as it is.
fn show_place(place: &mut Place, said: &str, theme: &Theme) {
    let Ok((mut widget, mut node)) = place.single_mut() else {
        return;
    };
    let line = if said.is_empty() {
        Line::default()
    } else {
        Line::from(vec![
            Span::raw(TITLE_GAP),
            Span::styled(said.to_owned(), theme.doc),
            Span::raw(TITLE_GAP),
        ])
    };
    let cells = Val::Em(f32::from(place_width(said)));
    if node.width != cells {
        node.width = cells;
    }
    *widget = UiWidget::new(Drawn(line));
}

/// The place as it is drawn: its cells blanked first, so the rule it stands
/// on does not show in the half of a wide glyph the text never writes.
#[derive(Debug)]
struct Drawn(Line<'static>);

impl TerminalWidget for Drawn {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        blank(area, buffer);
        Widget::render(&self.0, area, buffer);
    }
}

/// What the head calls what is open: the book, and the chapter where it
/// has a name of its own, after the site it is from and the day it was
/// published where it says, as a day where the reader is `now`.
fn titled(opened: &Opened, now: &ZonedDateTime) -> String {
    let title = opened.title();
    let chapter = chapter_beside(title, opened.chapter_name());
    let book = opened.book();
    let day = (book.published.as_deref()).and_then(|published| dated(published, now));
    [
        book.site.as_deref(),
        day.as_deref(),
        Some(title),
        Some(chapter),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(TITLE_SEPARATOR)
}

/// The day `published` falls on where the reader is `now`, as the reader's
/// language writes one, its year only where it is not this one.
///
/// A time stamped with a zone is taken into the reader's, for a site that
/// stamps in UTC: what it dates 11/29 in Taipei it stamps 11/28 16:00Z. One
/// with no zone, or a bare day, is taken as written.
fn dated(published: &str, now: &ZonedDateTime) -> Option<String> {
    let day: Date = match published.parse::<Timestamp>() {
        Ok(stamped) => now.time_zone().to_datetime(stamped).date(),
        Err(_) => published.get(..DATE_LEN)?.parse().ok()?,
    };
    let format = if day.year() == now.date().year() {
        t!("frame.date")
    } else {
        t!("frame.date-year")
    };
    strtime::format(format.as_ref(), day).ok()
}

#[cfg(test)]
mod tests {
    use crate::common::text::as_book;
    use jiff::ZonedDateTime;
    use jiff::civil::date;
    use jiff::tz::{Offset, TimeZone};

    use super::{fitting, titled};
    use crate::ui::book::opened::Opened;
    use crate::ui::test_harness::{fixture_book, headless_book_app, run_command, settle, voiced};
    use crate::ui::text::display_width;
    use plurimus::terminal::TerminalSize;
    use plurimus::testing::composed_frame;

    /// The head's right names the place in the book, the chapter where
    /// there is more than one, and follows it; the keys to the news and the
    /// settings are not there.
    #[test]
    fn the_head_names_the_place_in_the_book() {
        let mut app = voiced(headless_book_app(Some(fixture_book(&[
            "今天天氣很好。",
            "你好。",
        ]))));
        settle(&mut app);
        let named = head(&app);
        assert!(named.contains("章  1/2 · 頁  1/1 · 橫"), "{named}");
        assert!(
            !named.contains("新 聞") && !named.contains("設 定"),
            "{named}"
        );
        assert!(
            named.contains("傾 城 之 戀"),
            "the place hid the title: {named}"
        );

        run_command(&mut app, "chapter-next");
        settle(&mut app);
        assert!(head(&app).contains("章  2/2"), "{}", head(&app));

        run_command(&mut app, "orientation-toggle");
        settle(&mut app);
        assert!(head(&app).contains("· 直"), "{}", head(&app));

        let long = "今天天氣很好。".repeat(200);
        let mut paged = headless_book_app(Some(fixture_book(&[long.as_str()])));
        settle(&mut paged);
        run_command(&mut paged, "page-next");
        settle(&mut paged);
        assert!(head(&paged).contains("頁  2/"), "{}", head(&paged));

        let mut alone = headless_book_app(Some(fixture_book(&["今天天氣很好。"])));
        settle(&mut alone);
        assert!(!head(&alone).contains("1/1 · 頁"), "{}", head(&alone));
        assert!(head(&alone).contains("頁  1/1"), "{}", head(&alone));
    }

    /// A narrow head keeps the page: the way the text runs goes first, then
    /// the chapter.
    #[test]
    fn a_narrow_head_says_less_of_the_place() {
        let places = [
            "Chapter 1/20 · Page 3/9 · Vertical",
            "Chapter 1/20 · Page 3/9",
            "Page 3/9",
        ];
        let places = places.map(str::to_owned);
        // The title's least, the gap either side of both, and the ends.
        let beside = |place: &str| display_width(place) + 10 + 4 + 8;
        let (all, chaptered) = (beside(&places[0]), beside(&places[1]));

        assert_eq!(fitting(all, &places), places[0]);
        assert_eq!(fitting(all - 1, &places), places[1]);
        assert_eq!(fitting(chaptered, &places), places[1]);
        assert_eq!(fitting(chaptered - 1, &places), places[2]);
        assert_eq!(fitting(0, &places), places[2]);
    }

    /// The title is cut to what the place leaves it, and keeps its corner.
    #[test]
    fn a_narrow_head_never_covers_the_title() {
        let texts = ["今天天氣很好。"; 20];
        let mut app = headless_book_app(Some(fixture_book(&texts)));
        app.insert_resource(TerminalSize::new(40, 12));
        settle(&mut app);
        settle(&mut app);

        let head = head(&app);
        assert!(head.starts_with("╭ 傾 城"), "{head}");
        assert!(head.contains("頁  1/1") && !head.contains('橫'), "{head}");
    }

    fn head(app: &bevy_app::App) -> String {
        composed_frame(app)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned()
    }

    /// The frame's head is the first row, the book named in it between
    /// its rounded corners.
    #[test]
    fn the_head_of_the_frame_names_the_book() {
        let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。"])));
        settle(&mut app);
        let head = head(&app);

        assert!(head.starts_with('╭') && head.ends_with('╮'), "{head}");
        assert!(head.contains("傾 城 之 戀"), "{head}");
    }

    /// The head names the chapter beside the book, and follows it.
    #[test]
    fn the_head_names_the_chapter_beside_the_book() {
        let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。"])));
        settle(&mut app);
        assert!(
            head(&app).contains("傾 城 之 戀  · 第 1章"),
            "{}",
            head(&app)
        );

        run_command(&mut app, "chapter-next");
        settle(&mut app);

        assert!(head(&app).contains("第 2章"), "{}", head(&app));
    }

    /// The badge says the voice is at work: loading counts, and a voice
    /// loaded and idle shows none.
    #[test]
    fn the_head_is_badged_while_the_voice_works() {
        let mut loading = headless_book_app(Some(fixture_book(&["今天天氣很好。"])));
        settle(&mut loading);
        assert!(head(&loading).contains('●'), "{}", head(&loading));

        let mut idle = voiced(headless_book_app(Some(fixture_book(&["今天天氣很好。"]))));
        settle(&mut idle);
        assert!(
            !composed_frame(&idle).contains('●'),
            "{}",
            composed_frame(&idle)
        );
    }

    /// An article read from a site, published as `published` says.
    fn article(published: Option<&str>) -> Opened {
        let mut book = as_book("颱風來襲".to_owned(), "颱風預計今晚登陸。".to_owned());
        book.chapters[0].title = Some(book.title.clone());
        book.site = Some("新聞網".to_owned());
        book.published = published.map(str::to_owned);
        Opened::opened_at(book, 0)
    }

    /// 2026-12-02 in a zone `hours` from UTC.
    fn on_the_second(hours: i8) -> ZonedDateTime {
        let zone = TimeZone::fixed(Offset::constant(hours));
        date(2026, 12, 2).to_zoned_datetime(zone).unwrap()
    }

    /// An article is headed by its site and the day it was published, the
    /// year only when it is not this one, and its headline once.
    #[test]
    fn an_article_is_headed_by_its_site_its_day_and_its_headline_once() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let taipei = on_the_second(8);

        assert_eq!(
            titled(&article(Some("2026-12-02T03:00:00+08:00")), &taipei),
            "新聞網 · 12月2日 · 颱風來襲"
        );
        assert_eq!(
            titled(&article(Some("2025-11-28T15:00:00Z")), &taipei),
            "新聞網 · 2025年11月28日 · 颱風來襲"
        );
        assert_eq!(
            titled(&article(Some("yesterday")), &taipei),
            "新聞網 · 颱風來襲"
        );
        assert_eq!(titled(&article(None), &taipei), "新聞網 · 颱風來襲");
    }

    /// A time stamped in UTC is the reader's day: what a site in Taipei
    /// dates 11/29 it may stamp 11/28 16:00Z. A bare day is as written.
    #[test]
    fn a_stamped_time_is_headed_by_the_readers_day() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let stamped = article(Some("2026-11-28T16:00:00Z"));
        assert_eq!(
            titled(&stamped, &on_the_second(8)),
            "新聞網 · 11月29日 · 颱風來襲"
        );
        assert_eq!(
            titled(&stamped, &on_the_second(0)),
            "新聞網 · 11月28日 · 颱風來襲"
        );
        for hours in [-8, 8] {
            assert_eq!(
                titled(&article(Some("2026-11-28")), &on_the_second(hours)),
                "新聞網 · 11月28日 · 颱風來襲"
            );
        }
        // The year goes by the reader's day too.
        assert_eq!(
            titled(&article(Some("2025-12-31T16:00:00Z")), &on_the_second(8)),
            "新聞網 · 1月1日 · 颱風來襲"
        );
    }

    /// A book whose one chapter is named after it is named once.
    #[test]
    fn a_chapter_named_as_its_book_is_not_named_twice() {
        let mut book = as_book("傾城之戀".to_owned(), "今天天氣很好。".to_owned());
        book.chapters[0].title = Some(book.title.clone());

        assert_eq!(
            titled(&Opened::opened_at(book, 0), &on_the_second(8)),
            "傾城之戀"
        );
    }
}
