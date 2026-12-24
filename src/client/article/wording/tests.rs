use crate::client::article::article;

const PAGE: &str = "https://news.example/a/typhoon";

const OPENING: &str =
    "颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。";
const MIDDLE: &str = "交通部表示，各地港口與機場將視風雨情況調整班次，旅客出發前應先查詢最新資訊。";
const CLOSING: &str =
    "農委會也呼籲農民提早採收，加強田間排水，以減少可能的農業損失與後續的價格波動。";

/// The lines read of an article with `start`, `middle` and `end` set around
/// its paragraphs, its headline left off.
fn read(start: &str, middle: &str, end: &str) -> Vec<String> {
    let html = format!(
        "<html><head><title>颱風</title></head><body><article>{start}<p>{OPENING}</p>{middle}<p>{MIDDLE}</p><p>{CLOSING}</p>{end}</article></body></html>"
    );
    let book = article(&html, PAGE).expect("an article").book;
    let headline = 1;
    (book.chapters[0].text.lines().skip(headline))
        .map(str::to_owned)
        .collect()
}

/// What each site was seen to set on 2026-12-22, and what it shielded from
/// the trim: 自由時報's age notice the caption after it, 中央社's copyright
/// line and 報導者's appeal the lines above.
#[test]
fn a_sites_own_wording_goes_wherever_it_stands() {
    for (start, middle, end) in [
        (
            "<div><h6>您即將進入之新聞內容<span> 需滿18歲 </span>方可瀏覽。</h6></div><p>根據「電腦網路內容分級處理辦法」修正條文第六條第三款規定，已於網站首頁或各該限制級網頁，依台灣網站分級推廣基金會規定作標示。 台灣網站分級推廣基金會（TICRF）網站：http://www.ticrf.org.tw</p><p>台中捷運藍線地下段首件土建工程今天簽約。（市府提供）</p>",
            "",
            "",
        ),
        (
            "",
            "",
            "<p>支持中央社</p><p>選擇與事實站在一起，您的每一份贊助，都是守護新聞自由的力量</p><p>下載中央社「一手新聞」APP，即時掌握最新消息</p><p>本網站之文字、圖片及影音，非經授權，不得轉載、公開播送或公開傳輸及利用。</p>",
        ),
        (
            "",
            "",
            "<p>用行動支持報導者</p><p>獨立的精神，是自由思想的條件。獨立的媒體，才能守護公共領域，讓自由的討論和真相浮現。</p><p>在艱困的媒體環境，《報導者》堅持以非營利組織的模式投入公共領域的調查與深度報導。</p><p>你的支持能幫助《報導者》持續追蹤國內外新聞事件的真相、打造多元進步的媒體環境。</p>",
        ),
        (
            "",
            r##"<p><a href="#end-of-youtube-content">跳過 YouTube 帖子</a></p><p>告知: BBC不對外來網站内容負責 YouTube 内容可能包含廣告</p><p id="end-of-youtube-content">結尾 YouTube 帖子</p><p><a href="#end-of-twitter-content">跳過 X 帖子</a></p><p>告知: BBC不對外來網站内容負責</p><p id="end-of-twitter-content">結尾 X 帖子</p>"##,
            "",
        ),
    ] {
        assert_eq!(
            read(start, middle, end),
            [OPENING, MIDDLE, CLOSING],
            "{start}{middle}{end}"
        );
    }
}

/// An article of nothing but such lines is not emptied.
#[test]
fn an_article_that_is_all_wording_is_kept_whole() {
    let notice = "本網站之文字、圖片及影音，非經授權，不得轉載、公開播送或公開傳輸及利用。";
    let html = format!(
        "<html><head><title>聲明</title></head><body><article>{}</article></body></html>",
        format!("<p>{notice}</p>").repeat(6)
    );

    let book = article(&html, PAGE).expect("an article").book;

    assert!(book.chapters[0].text.contains(notice));
}
