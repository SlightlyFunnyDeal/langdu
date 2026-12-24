//! The lines a site sets that no shape tells from the article's own - an age
//! notice, a copyright line, an appeal - known by their own wording, and the
//! links it sets among the article's.

use dom_query::NodeRef;

use super::drop_blocks;

/// What a site's line says, as the site writes it and as the text reads it,
/// with no space beside Chinese. Each is long enough that an article would
/// hold it only by quoting the site.
const SITE_WORDING: [&str; 7] = [
    // 自由時報
    "需滿18歲方可瀏覽",
    "依台灣網站分級推廣基金會規定作標示",
    // 中央社
    "非經授權，不得轉載、公開播送或公開傳輸",
    // 報導者
    "獨立的媒體，才能守護公共領域",
    "堅持以非營利組織的模式投入公共領域",
    "你的支持能幫助《報導者》",
    // BBC 中文, over what it embeds
    "BBC不對外來網站内容負責",
];

/// What BBC 中文's lines before and after an embedded post start with, and what
/// they end in, with the name of the post's site between.
const EMBED_STARTS: [&str; 2] = ["跳過", "結尾"];
const EMBED_END: &str = "帖子";

/// What a link of the site's own ends in, as it is listed: 中央社's donations
/// and its apps, and 科技新報's page on donating.
const SITE_LINKS: [&str; 3] = ["小額贊助", "App下載", "《關於請喝咖啡的Q & A》"];

/// Whether a link listed as `text` is the site's own.
pub(super) fn is_site_link(text: &str) -> bool {
    SITE_LINKS.iter().any(|said| text.ends_with(said))
}

/// Takes every block under `root` that holds a site's wording out of the
/// article, a heading too, unless they are all it holds.
pub(super) fn drop(root: &NodeRef) {
    drop_blocks(root, |_, text| {
        SITE_WORDING.iter().any(|said| text.contains(said)) || is_embed_mark(text)
    });
}

/// Whether `text` is all that marks where an embedded post starts or ends.
fn is_embed_mark(text: &str) -> bool {
    EMBED_STARTS.iter().any(|start| text.starts_with(start)) && text.ends_with(EMBED_END)
}

#[cfg(test)]
mod tests;
