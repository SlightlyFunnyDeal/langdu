//! The news sources followed before a reader chooses their own, by the
//! names they call themselves.

use super::Feed;

/// The feeds followed until a reader changes the list, each checked to list
/// Traditional-Chinese articles a page fetch can read.
const DEFAULT_FEEDS: [(&str, &str); 7] = [
    ("BBC 中文", "https://feeds.bbci.co.uk/zhongwen/trad/rss.xml"),
    ("中央社", "https://feeds.feedburner.com/rsscna/politics"),
    ("公視新聞", "https://news.pts.org.tw/xml/newsfeed.xml"),
    ("自由時報", "https://news.ltn.com.tw/rss/all.xml"),
    ("報導者", "https://www.twreporter.org/a/rss2.xml"),
    ("中央廣播電台", "https://www.rti.org.tw/rss"),
    ("科技新報", "https://technews.tw/feed/"),
];

/// The feeds followed where the settings name none.
#[must_use]
pub fn default_feeds() -> Vec<Feed> {
    DEFAULT_FEEDS
        .iter()
        .map(|(name, url)| Feed {
            name: (*name).to_owned(),
            url: (*url).to_owned(),
        })
        .collect()
}
