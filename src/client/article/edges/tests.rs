use dom_query::Document;

use super::trim;
use crate::client::article::block_nodes;

const OPENING: &str =
    "颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。";
const CLOSING: &str =
    "農委會也呼籲農民提早採收，加強田間排水，以減少可能的農業損失與後續的價格波動。";

/// The blocks left of `body` once its ends are trimmed.
fn trimmed(body: &str) -> Vec<String> {
    let document = Document::from(format!("<html><body>{body}</body></html>"));
    trim(&document.root());
    block_nodes(&document.root())
        .map(|(_, text)| text)
        .collect()
}

/// The article between `start` and `end`.
fn around(start: &str, end: &str) -> String {
    format!("{start}<p>{OPENING}</p><p>{CLOSING}</p>{end}")
}

/// What each site was seen to set before its article on 2026-12-02.
#[test]
fn the_lines_a_site_sets_before_an_article_go() {
    for start in [
        "<ul><li><span>Author,</span>丹尼爾·托馬斯（Daniel Thomas）</li><li><span>Role,</span>BBC 記者</li></ul>\
         <p><span>Published </span><time>2026年12月1日</time></p><p>閱讀時間: 3分鐘</p>",
        "<p>Nvidia：揭秘這家遊戲晶片製造商如何成為市值數兆美元的AI巨頭</p>",
        "<p><time>2026/12/2 03:00</time>（12/2 07:40更新）</p>",
        "<p>發布時間：2026/12/12 17:33更新時間：2026/12/12 17:33</p>",
        "<p>台股4萬2穩了？韓股漲近3％日經飆逾千點</p><p>重返4萬2！台積電喊衝，指數漲逾1100點。（資料照）</p>",
        "<p>2026/12/02 09:05文／記者吳佩樺</p>",
        "<p>2026地方大選直擊</p><p>張登及：民進黨小勝，國民黨勉強過關，民眾黨穩住陣腳</p>",
    ] {
        assert_eq!(trimmed(&around(start, "")), [OPENING, CLOSING], "{start}");
    }
}

/// A heading at the start stays and the site's lines behind it go, as BBC's
/// byline and 報導者's buttons were seen on 2026-12-22.
#[test]
fn the_lines_a_site_sets_behind_an_opening_heading_go() {
    for (heading, behind) in [
        (
            "我讓AI替我打電話，發現了什麼？",
            "<ul><li>Author,喬·泰迪（Joe Tidy）</li><li>Role, BBC網絡安全記者</li></ul><p>Published 2026年12月21日</p><p>閱讀時間: 3分鐘</p>",
        ),
        (
            "讀者投書",
            "<p>【投書】診斷是釐清原因，而非放棄規範</p><p>文字大小</p><p>分享</p><p>收藏</p>",
        ),
    ] {
        let start = format!("<h2>{heading}</h2>{behind}");

        assert_eq!(
            trimmed(&around(&start, "")),
            [heading, OPENING, CLOSING],
            "{behind}"
        );
    }
}

/// What each site was seen to set after its article, a heading left with
/// nothing after it among them.
#[test]
fn the_lines_a_site_sets_after_an_article_go() {
    for end in [
        "<p>不用抽不用搶現在用APP看新聞保證天天中獎點我下載APP按我看活動辦法</p><p>讀者留言</p><p>今日熱門新聞</p><p>看更多！請加入自由財經粉絲團</p>",
        "<p>《關於請喝咖啡的Q &amp; A》</p><h3>留給我們的話</h3><p>科技新知，時時更新</p>",
    ] {
        assert_eq!(trimmed(&around("", end)), [OPENING, CLOSING], "{end}");
    }
}

/// A short line that finishes its sentence is the article's, and so is
/// everything inside the two ends, however short.
#[test]
fn a_finished_line_and_the_middle_are_kept() {
    let body = format!(
        "<h2>各地準備</h2><p>{OPENING}</p><p>停班停課資訊</p><p>{CLOSING}</p><p>他說：「我們會努力。」</p>"
    );

    assert_eq!(
        trimmed(&body),
        [
            "各地準備",
            OPENING,
            "停班停課資訊",
            CLOSING,
            "他說：「我們會努力。」"
        ]
    );
}

/// The trim stops at a finished line, so what a site sets above one stays,
/// unless the line went by its wording before the trim.
#[test]
fn a_finished_site_line_ends_the_trim() {
    let end = "<p>小額贊助</p><p>本網站之文字、圖片及影音，非經授權，不得轉載、公開播送或公開傳輸及利用。</p>";

    assert_eq!(trimmed(&around("", end)).len(), 4);
}

/// An article of nothing but short lines - a poem, a list - is not trimmed
/// away to nothing.
#[test]
fn an_article_of_short_lines_is_kept_whole() {
    let body = "<p>床前明月光</p><p>疑是地上霜</p><p>舉頭望明月</p><p>低頭思故鄉</p>";

    assert_eq!(trimmed(body).len(), 4);
}
