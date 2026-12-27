use crate::reader::{BlockKind, Book};

use super::{article, collapsed, headline_of, is_url, read_kept};

const URL: &str = "https://news.example/typhoon";

/// A page around an article: navigation and a footer readability should
/// drop, and enough running text for it to call the middle an article.
fn page(lang: &str, article_html: &str) -> String {
    format!(
        r#"<!doctype html><html lang="{lang}"><head><title>颱風來襲</title></head>
<body><nav><a href="/">首頁</a> <a href="/news">新聞</a></nav>
<article>{article_html}
<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備，並注意強風豪雨帶來的影響。</p>
<p>交通部表示，各地港口與機場將視風雨情況調整班次，旅客出發前應先查詢最新資訊。</p>
<p>農委會也呼籲農民提早採收，加強田間排水，以減少可能的農業損失與後續的價格波動。</p>
</article><footer>版權所有</footer></body></html>"#
    )
}

fn read(lang: &str, article_html: &str) -> Book {
    article(&page(lang, article_html), URL)
        .expect("an article")
        .book
}

/// Each block's kind and the text its span slices out, which is what a
/// reader is shown and what a broken span would get wrong.
fn laid_out(book: &Book) -> Vec<(BlockKind, &str)> {
    let chapter = &book.chapters[0];
    chapter
        .blocks
        .iter()
        .map(|block| (block.kind.clone(), &chapter.text[block.span.clone()]))
        .collect()
}

fn texts(book: &Book) -> Vec<&str> {
    laid_out(book).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn headings_and_paragraphs_are_their_own_blocks() {
    let book = read("zh-TW", "<h1>颱風來襲</h1><h2>各地準備</h2>");
    let laid = laid_out(&book);

    assert_eq!(laid[0], (BlockKind::Heading(1), "颱風來襲"));
    assert_eq!(laid[1], (BlockKind::Heading(2), "各地準備"));
    assert!(
        laid[2..]
            .iter()
            .all(|(kind, _)| *kind == BlockKind::Paragraph)
    );
    assert_eq!(laid.len(), 5);
}

#[test]
fn the_text_is_the_blocks_joined_by_newlines() {
    let book = read("zh-TW", "<h1>颱風來襲</h1>");
    let chapter = &book.chapters[0];

    assert_eq!(chapter.text, texts(&book).join("\n"));
}

#[test]
fn a_caption_is_not_read() {
    let book = read(
        "zh-TW",
        "<h1>颱風來襲</h1><figure><img src=\"a.jpg\"><figcaption><p>圖像來源，路透社</p></figcaption></figure>",
    );

    assert!(texts(&book).iter().all(|text| !text.contains("圖像來源")));
}

#[test]
fn the_byline_is_not_read() {
    let book = read(
        "zh-TW",
        "<h1>颱風來襲</h1><p class=\"byline\" rel=\"author\">記者王小明</p>",
    );

    assert!(texts(&book).iter().all(|text| !text.contains("王小明")));
}

#[test]
fn a_quotation_is_one_quote_block() {
    let book = read(
        "zh-TW",
        "<h1>颱風來襲</h1><blockquote><p>請民眾提早做好準備，不要前往海邊。</p></blockquote>",
    );
    let quoted: Vec<_> = laid_out(&book)
        .into_iter()
        .filter(|(_, text)| text.contains("海邊"))
        .collect();

    assert_eq!(
        quoted,
        [(BlockKind::Quote, "請民眾提早做好準備，不要前往海邊。")]
    );
}

#[test]
fn a_paragraph_in_a_list_item_is_one_block() {
    let book = read(
        "zh-TW",
        "<h1>颱風來襲</h1><p>各地已陸續宣布防颱措施，以下為最新整理。</p><ul><li><p>停班停課資訊</p></li><li>交通管制路段</li></ul>",
    );
    let listed: Vec<_> = texts(&book)
        .into_iter()
        .filter(|text| text.contains("停班") || text.contains("管制"))
        .collect();

    assert_eq!(listed, ["停班停課資訊", "交通管制路段"]);
}

#[test]
fn a_missing_headline_is_put_back() {
    let book = read("zh-TW", "");

    assert_eq!(laid_out(&book)[0], (BlockKind::Heading(1), "颱風來襲"));
}

#[test]
fn a_chinese_page_keeps_its_language() {
    assert_eq!(read("zh-TW", "").language.as_deref(), Some("zh-TW"));
    assert_eq!(
        read("en", "").language.as_deref(),
        Some(crate::common::text::LANGUAGE)
    );
}

#[test]
fn a_page_with_no_article_names_the_url() {
    let refused = article("<html><body><nav>首頁</nav></body></html>", URL).unwrap_err();

    assert!(refused.contains(URL), "{refused}");
}

#[test]
fn whitespace_is_dropped_beside_chinese_and_kept_between_words() {
    assert_eq!(collapsed("颱風預計\n    週三登陸"), "颱風預計週三登陸");
    assert_eq!(
        collapsed("  AI   晶片 需求\tNVIDIA GPU "),
        "AI晶片需求NVIDIA GPU"
    );
}

#[test]
fn only_a_web_address_is_a_url() {
    assert!(is_url("https://www.cna.com.tw/news/a.aspx"));
    assert!(is_url("http://example.com"));
    assert!(!is_url("books/三國演義.epub"));
    assert!(!is_url("ftp://example.com/a.txt"));
}

#[test]
fn a_headline_the_site_names_itself_after_is_not_repeated() {
    let html = page("zh-TW", "<h1>颱風來襲</h1>").replace(
        "<title>颱風來襲</title>",
        "<title>颱風來襲 - 新聞網</title>",
    );
    let book = article(&html, URL).expect("an article").book;

    assert_eq!(laid_out(&book)[0], (BlockKind::Heading(1), "颱風來襲"));
    assert_eq!(
        texts(&book)
            .iter()
            .filter(|t| t.contains("颱風來襲"))
            .count(),
        1
    );
}

#[test]
fn the_site_is_taken_off_either_end_of_the_title() {
    assert_eq!(headline_of("颱風來襲 - 新聞網"), "颱風來襲");
    assert_eq!(
        headline_of("新聞網｜颱風來襲，各地嚴陣以待"),
        "颱風來襲，各地嚴陣以待"
    );
    assert_eq!(
        headline_of("分析：普京重返國際舞台 - BBC News 中文"),
        "分析：普京重返國際舞台"
    );
    assert_eq!(headline_of("颱風來襲"), "颱風來襲");
    assert_eq!(headline_of("Typhoon nears - News Site"), "Typhoon nears");
}

/// A wiki names a page to search engines as its writer did, in Simplified
/// here, and only its own heading is in the script asked for, whole.
#[test]
fn a_wiki_page_is_titled_by_its_own_heading() {
    let named = r#"<script type="application/ld+json">{"@context":"https:\/\/schema.org","@type":"Article","name":"\u7ea2\u697c\u68a6","headline":"\u6e05\u4ee3\u5c0f\u8bf4"}</script>"#;
    let heading = r#"<h1 id="firstHeading" class="firstHeading mw-first-heading"><span class="mw-page-title-main">紅樓夢 - 上</span></h1>"#;
    let html = page("zh-Hant-TW", "")
        .replace(
            "<title>颱風來襲</title>",
            "<title>紅樓夢 - 上 - 維基百科，自由的百科全書</title>",
        )
        .replace("</head>", &format!("{named}</head>"));
    let title = |html: &str| article(html, URL).expect("an article").book.title;

    assert_eq!(title(&html), "红楼梦");
    let wiki = html.replace("<article>", &format!("{heading}<article>"));
    assert_eq!(title(&wiki), "紅樓夢-上");
}

#[test]
fn headings_with_nothing_after_them_are_not_read() {
    let html = page("zh-TW", "<h1>颱風來襲</h1>").replace(
        "</article>",
        "<h2>更多相關內容</h2><h2>探索更多</h2></article>",
    );
    let book = article(&html, URL).expect("an article").book;

    assert!(texts(&book).iter().all(|text| !text.contains("更多")));
    assert_eq!(
        laid_out(&book).last().map(|(kind, _)| kind.clone()),
        Some(BlockKind::Paragraph)
    );
}

/// A note 報導者 sets inside a sentence, shown on its page when the term is
/// clicked, leaves the sentence whole. Its markup, 2026-12-20.
#[test]
fn a_note_on_a_term_does_not_end_its_paragraph() {
    let noted = r#"<div><span>學校也申請了</span><abbr title="分為兩類。"><span>特教助理員<span></span></span><div><div>分為兩類。</div><div>另見說明。</div></div></abbr><span>，阿玄仍持續出現攻擊行為。</span></div>"#;
    let book = read("zh-TW", noted);

    assert!(texts(&book).contains(&"學校也申請了特教助理員，阿玄仍持續出現攻擊行為。"));
    assert!(texts(&book).iter().all(|text| !text.contains("兩類")));
}

/// The title of the drawing 報導者 sets under each picture of a gallery is in
/// neither the text nor the book's name. Its markup, 2026-12-22.
#[test]
fn a_drawings_title_is_in_neither_the_text_nor_the_name() {
    let picture = r#"<div><div><div><svg width="54" height="57"><title>Fill 1</title><path d="M5 112"></path></svg></div><div><img alt="圖說" src="a.jpg"></div></div></div>"#;
    let gallery = format!("<div><div>{}</div></div>", picture.repeat(3));
    let book = read(
        "zh-TW",
        &format!("<p>各地已陸續宣布防颱措施。</p>{gallery}"),
    );

    assert_eq!(book.title, "颱風來襲");
    assert!(texts(&book).iter().all(|text| !text.contains("Fill")));
}

/// A copy read back is the book it was kept with, byte for byte - which is
/// what keeps a reader's place and every clip spoken for it.
#[test]
fn a_kept_copy_reads_back_as_the_same_book() {
    for article_html in [
        "<h2>小標</h2><p>颱風預計今晚登陸。</p>",
        "<blockquote><p>這是引文。</p></blockquote><ul><li><p>清單一</p></li><li>清單二</li></ul>",
        "<figure><img src=\"a.png\"><figcaption>圖說</figcaption></figure><p>正文 English words 在此。</p>",
        "<ul><li>清單一<ul><li>細項</li></ul></li><li>清單二</li></ul>",
    ] {
        let page = article(&page("zh-Hant", article_html), URL).expect("an article");

        let again = read_kept(&page.html).expect("a copy");

        assert_eq!(again.title, page.book.title, "{article_html}");
        assert_eq!(again.language, page.book.language);
        assert_eq!(again.chapters.len(), 1);
        let (kept, read) = (&page.book.chapters[0], &again.chapters[0]);
        assert_eq!(read.text, kept.text, "{article_html}");
        assert_eq!(read.blocks, kept.blocks);
        assert_eq!(
            crate::common::naming::book_name(&again),
            crate::common::naming::book_name(&page.book)
        );
    }
}

/// The copy kept holds only what is read: a dateline before the article is
/// in neither.
#[test]
fn the_copy_leaves_out_the_lines_a_site_sets_around_the_article() {
    let dateline = "2026/12/2 03:00（12/2 07:40更新）";
    let page = article(&page("zh-TW", &format!("<p>{dateline}</p>")), URL).expect("an article");

    assert!(!page.html.contains(dateline), "{}", page.html);
    assert!(texts(&page.book).iter().all(|text| *text != dateline));
}

/// A copy kept before its ends were trimmed reads back as it always did,
/// so the place kept in it still holds.
#[test]
fn a_copy_kept_untrimmed_reads_as_it_was_kept() {
    let kept = r#"<!doctype html><html lang="zh-Hant"><head><meta charset="utf-8"><title>颱風來襲</title><link rel="canonical" href="https://news.example/typhoon"></head><body><div><p>2026/12/2 03:00</p><p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p><p>小額贊助</p></div></body></html>"#;

    let book = read_kept(kept).expect("a copy");

    assert_eq!(
        texts(&book),
        [
            "颱風來襲",
            "2026/12/2 03:00",
            "颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。",
            "小額贊助"
        ]
    );
}

/// The copy keeps the site and the time the page says it was published,
/// and one naming no site is called by its host.
#[test]
fn a_copy_names_its_site_and_when_it_was_published() {
    let html = page("zh-TW", "").replace(
        "<title>",
        r#"<meta property="og:site_name" content=" BBC News 中文 "><meta property="article:published_time" content="2026-12-02T03:00:00+08:00"><title>"#,
    );
    let book = article(&html, URL).expect("an article").book;

    assert_eq!(book.site.as_deref(), Some("BBC News 中文"));
    assert_eq!(book.published.as_deref(), Some("2026-12-02T03:00:00+08:00"));
    let unnamed = article(&page("zh-TW", ""), "https://www.news.example/a")
        .expect("an article")
        .book;
    assert_eq!(unnamed.site.as_deref(), Some("news.example"));
    assert_eq!(unnamed.published, None);
}

/// A page whose markup readability finds no time in is dated by the one BBC
/// names, else by the day its address is filed under, as 科技新報's are.
#[test]
fn a_page_is_dated_by_a_named_meta_or_its_address() {
    const FILED: &str = "https://technews.example/2026/12/20/typhoon/";
    let undated = page("zh-TW", "");
    let named = undated.replace(
        "<title>",
        r#"<meta name="article:published_time" content="2026-12-20T08:14:52.708Z"><title>"#,
    );
    let published = |html: &str, url: &str| article(html, url).expect("an article").book.published;

    for url in [URL, FILED] {
        assert_eq!(
            published(&named, url).as_deref(),
            Some("2026-12-20T08:14:52.708Z"),
            "{url}"
        );
    }
    assert_eq!(published(&undated, FILED).as_deref(), Some("2026-12-20"));
    let kept = article(&undated, FILED).expect("an article").html;
    assert!(
        !kept.contains("article:published_time"),
        "dated when kept, so a copy kept before would not be: {kept}"
    );
    for url in [
        URL,
        "https://news.example/2026/13/20/typhoon",
        "https://news.example/a/1234/56/7",
        "https://news.example/2026/12/typhoon",
    ] {
        assert_eq!(published(&undated, url), None, "{url}");
    }
}
