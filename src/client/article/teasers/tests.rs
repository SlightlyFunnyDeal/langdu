use crate::reader::Book;

use crate::client::article::article;

const PAGE: &str = "https://news.example/a/typhoon";

/// Running text enough for readability to call the page an article.
const PARAGRAPHS: [&str; 3] = [
    "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。</p>",
    "<p>交通部表示，各地港口與機場將視風雨情況調整班次，旅客出發前應先查詢最新資訊。</p>",
    "<p>農委會也呼籲農民提早採收，加強田間排水，以減少可能的農業損失與後續的價格波動。</p>",
];

/// The article with `middle` between its first paragraphs and `after`
/// following its last.
fn read(middle: &str, after: &str) -> Book {
    let [first, second, third] = PARAGRAPHS;
    let html = format!(
        "<html><head><title>颱風</title></head><body><article>{first}{middle}{second}{third}{after}</article></body></html>"
    );
    article(&html, PAGE).expect("an article").book
}

fn is_in_text(book: &Book, words: &str) -> bool {
    book.chapters[0].text.contains(words)
}

fn is_listed(book: &Book, url: &str) -> bool {
    book.links.iter().any(|link| link.url == url)
}

#[test]
fn a_teaser_between_paragraphs_leaves_the_text_and_keeps_its_link() {
    let book = read(
        r#"<p><a href="/b/sticker">颱風假一宣布！全台貼圖傳送量破7千萬次</a></p>"#,
        "",
    );

    assert!(!is_in_text(&book, "貼圖傳送量"));
    assert!(is_listed(&book, "https://news.example/b/sticker"));
}

/// The stories listed after an article are teasers too, and shaped like
/// the site's lines its end loses: their links outlast that trim.
#[test]
fn the_stories_listed_after_the_article_keep_their_links() {
    let book = read(
        "",
        r#"<ul><li><a href="/b/stocks">台股高點急殺1604點逾千家大跳水</a></li><li><a href="/b/yen">美元強勢日圓跌破160再現甜甜價</a></li></ul>"#,
    );

    assert!(!is_in_text(&book, "台股高點"));
    let read: Vec<_> = book.links.iter().map(|link| link.url.as_str()).collect();
    assert_eq!(
        read,
        vec![
            "https://news.example/b/stocks",
            "https://news.example/b/yen"
        ]
    );
}

#[test]
fn a_teaser_inside_a_list_items_paragraph_leaves_with_its_item() {
    let book = read(
        r#"<ul><li><p><a href="/b/sticker">颱風假一宣布全台貼圖傳送量破7千萬次</a></p></li></ul>"#,
        "",
    );

    assert!(!is_in_text(&book, "貼圖傳送量"));
}

/// A story's card - its headline inside the link rather than the link
/// inside it - is a teaser too.
#[test]
fn a_teaser_inside_its_link_leaves_the_text() {
    let book = read(
        r#"<a href="/b/prev"><b>上一則</b><p>北京踢鐵板假訊息網攻恐嚇全出動</p></a>"#,
        "",
    );

    assert!(!is_in_text(&book, "北京踢鐵板"));
    assert!(is_listed(&book, "https://news.example/b/prev"));
}

/// A sentence that happens to be wholly linked is the article's own.
#[test]
fn a_wholly_linked_sentence_stays() {
    let book = read(
        r#"<p><a href="https://moh.example/notice">詳見衛福部公告。</a></p>"#,
        "",
    );

    assert!(is_in_text(&book, "詳見衛福部公告。"));
}

/// Words outside the link - a label before it - make it no teaser, so
/// 報導者's 「★延伸閱讀：」 lines stay.
#[test]
fn a_line_with_words_outside_its_link_stays() {
    let book = read(
        r#"<p>★延伸閱讀：<a href="/b/view">〈蔣萬安成為白營議員母雞〉</a></p>"#,
        "",
    );

    assert!(is_in_text(&book, "延伸閱讀"));
}

/// A link to somewhere on the article's own page goes to no other story.
#[test]
fn a_line_linking_only_to_its_own_page_stays() {
    let book = read(r##"<p><a href="#routes">颱風路徑圖</a></p>"##, "");

    assert!(is_in_text(&book, "颱風路徑圖"));
}

/// A headline is one whatever it ends in and however long: a question, or a
/// source 科技新報 names in English, 2026-12-22.
#[test]
fn a_teaser_is_known_whatever_its_end_and_its_length() {
    for headline in [
        "台股4萬2穩了？",
        "台股重返4萬2！",
        "Sony will receive $500 million in tariff refunds, but a judge says it won’t have to give any to PS5 customers",
        "Google Put Ads in AI Mode. Can You See What They Cost You?",
    ] {
        let book = read(&format!(r#"<p><a href="/b/stocks">{headline}</a></p>"#), "");

        assert!(!is_in_text(&book, headline), "{headline}");
        assert!(is_listed(&book, "https://news.example/b/stocks"));
    }
}
