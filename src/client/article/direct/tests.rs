use crate::client::article::article;

const PAGE: &str = "https://news.example/a/typhoon";

/// Running text enough for readability to call the page an article.
const PARAGRAPHS: &str = "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。</p><p>交通部表示，各地港口與機場將視風雨情況調整班次，旅客出發前應先查詢最新資訊。</p><p>農委會也呼籲農民提早採收，加強田間排水，以減少可能的農業損失與後續的價格波動。</p>";

/// The lines `html` is read as, set after the article's paragraphs and
/// before `after`.
fn read(html: &str, after: &str) -> Vec<String> {
    let page = format!(
        "<html><head><title>颱風</title></head><body><article>{PARAGRAPHS}{html}{after}</article></body></html>"
    );
    let book = article(&page, PAGE).expect("an article").book;
    let headline = 1;
    (book.chapters[0].text.lines().skip(headline))
        .filter(|line| !PARAGRAPHS.contains(&format!("<p>{line}</p>")))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_list_items_own_line_is_read_beside_the_block_it_holds() {
    for (item, read_as) in [
        (
            "<li>防颱準備<ul><li>儲水</li><li>備糧</li></ul></li>",
            vec!["防颱準備", "儲水", "備糧"],
        ),
        (
            "<li>停班停課<p>各縣市今晚公布。</p></li>",
            vec!["停班停課", "各縣市今晚公布。"],
        ),
        (
            "<li><p>各縣市今晚公布。</p>請留意<b>最新</b>消息</li>",
            vec!["各縣市今晚公布。", "請留意最新消息"],
        ),
        (
            "<li>\n  <p>各縣市今晚公布。</p>\n</li>",
            vec!["各縣市今晚公布。"],
        ),
    ] {
        assert_eq!(
            read(&format!("<ul>{item}</ul>"), PARAGRAPHS),
            read_as,
            "{item}"
        );
    }
}

/// What a paragraph cannot hold parts the lines around it, and a caption
/// among them is still a caption.
#[test]
fn what_a_paragraph_cannot_hold_parts_the_lines_around_it() {
    for apart in [
        r#"<figure><img src="a.jpg"><figcaption>圖為去年颱風</figcaption></figure>"#,
        "<pre>$ ls</pre>",
        "<center>＊</center>",
    ] {
        let item = format!("<ul><li>停班停課{apart}名單如下<p>各縣市今晚公布。</p></li></ul>");

        assert_eq!(
            read(&item, PARAGRAPHS),
            ["停班停課", "名單如下", "各縣市今晚公布。"],
            "{apart}"
        );
    }
}

/// The item's own line is a block before the site's lines are looked for,
/// so one taken from beside it leaves it as it was.
#[test]
fn an_items_own_line_outlasts_what_the_site_set_beside_it() {
    let teaser = r#"<ul><li>停班停課<p><a href="/b/other">另一則颱風報導</a></p></li></ul>"#;
    let at_the_end = "<ul><li>各縣市今晚公布。<p>分享本文</p></li></ul>";

    assert_eq!(read(teaser, PARAGRAPHS), ["停班停課"]);
    assert_eq!(read(at_the_end, ""), ["各縣市今晚公布。"]);
}

/// What stands bare in a quotation is its credit, which is not read.
#[test]
fn a_quotations_credit_stays_unread() {
    let quoted = "<blockquote><p>請民眾提早準備。</p><cite>氣象署</cite></blockquote>";

    assert_eq!(read(quoted, PARAGRAPHS), ["請民眾提早準備。"]);
}
