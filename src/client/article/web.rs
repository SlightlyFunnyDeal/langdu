//! What feeds and pages are fetched through.

#[cfg_attr(target_arch = "wasm32", path = "web/page.rs")]
pub(crate) mod network;

use std::time::Duration;

use rust_i18n::t;
use web_time::{SystemTime, UNIX_EPOCH};

use self::network::get_typed;
use super::{Page, article, charset, open_sites};
use crate::common::command::IN_A_PAGE;

/// How long a fetch may take, redirects and body included.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The most bytes an address is read for.
const MOST: u32 = 10 * 1024 * 1024;

/// What an address holds, and the type its answer says that is.
type Typed = (Vec<u8>, Option<String>);

/// What answers an address.
#[derive(Debug, Clone)]
pub enum Web {
    /// The network, which answers nothing in a test build.
    Network,
    /// A body for each address a test gave, and a failure for any other.
    #[cfg(test)]
    Canned {
        answers: std::sync::Arc<std::collections::HashMap<String, Vec<u8>>>,
        is_in_a_page: bool,
    },
}

impl Web {
    /// Answering each address with its body.
    #[cfg(test)]
    pub fn canned(answers: &[(&str, impl AsRef<[u8]>)]) -> Self {
        Self::answering(answers, false)
    }

    /// The same, asked as a page of a browser asks.
    #[cfg(test)]
    pub fn canned_in_a_page(answers: &[(&str, impl AsRef<[u8]>)]) -> Self {
        Self::answering(answers, true)
    }

    #[cfg(test)]
    fn answering(answers: &[(&str, impl AsRef<[u8]>)], is_in_a_page: bool) -> Self {
        let answers = answers
            .iter()
            .map(|(url, body)| ((*url).to_owned(), body.as_ref().to_vec()))
            .collect();
        Self::Canned {
            answers: std::sync::Arc::new(answers),
            is_in_a_page,
        }
    }

    /// Whether this asks as a page of a browser does, which may read a site
    /// only as the site lets any other.
    const fn is_in_a_page(&self) -> bool {
        match self {
            Self::Network => IN_A_PAGE,
            #[cfg(test)]
            Self::Canned { is_in_a_page, .. } => *is_in_a_page,
        }
    }

    /// The whole hours since 1970, or none in a test.
    fn hour(&self) -> u64 {
        match self {
            Self::Network => {
                let since = SystemTime::now().duration_since(UNIX_EPOCH);
                since.map_or(0, |since| since.as_secs() / 3600)
            }
            #[cfg(test)]
            Self::Canned { .. } => 0,
        }
    }

    /// Fetches the page at `url` and reads the article out of it.
    ///
    /// # Errors
    ///
    /// The page could not be fetched, answered with anything but success, was
    /// for too much of it unreadable in the encoding it names, or held no
    /// article.
    pub async fn page(&self, url: &str) -> Result<Page, String> {
        let unfetchable =
            |error: String| t!("article.unfetchable", url = url, error = error).into_owned();
        if let Some(html) = self.open_page(url).await.map_err(unfetchable)? {
            return article(&html, url);
        }
        let (bytes, content_type) = self.typed(url).await.map_err(unfetchable)?;
        let html = charset::decoded(&bytes, content_type.as_deref()).map_err(|encoding| {
            t!("article.undecodable", url = url, encoding = encoding).into_owned()
        })?;
        article(&html, url)
    }

    /// The page at `url` as its site gives it to a page of a browser; nothing
    /// outside of one, nor where the site has no such way.
    async fn open_page(&self, url: &str) -> Result<Option<String>, String> {
        if !self.is_in_a_page() {
            return Ok(None);
        }
        if let Some(asked) = open_sites::wiki_address(url) {
            let (answer, _) = self.typed(&asked).await?;
            return open_sites::wiki_page(&answer, url).map(Some);
        }
        let Some(asked) = open_sites::post_address(url, self.hour()) else {
            return Ok(None);
        };
        let answer = self.typed(&asked).await.ok();
        Ok(answer.and_then(|(answer, _)| open_sites::post_page(&answer, url)))
    }

    /// The bytes at `url`, which is what a feed is read from: in a page of a
    /// browser, the posts of the site it is at, where that lists them.
    ///
    /// # Errors
    ///
    /// The address could not be fetched, or answered with anything but
    /// success; the reason alone, for a caller to say where it was fetching.
    pub async fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        if self.is_in_a_page()
            && let Some(asked) = open_sites::posts_address(url, self.hour())
            && let Ok((posts, _)) = self.typed(&asked).await
            && let Some(feed) = open_sites::posts_feed(&posts)
        {
            return Ok(feed);
        }
        self.typed(url).await.map(|(bytes, _)| bytes)
    }

    /// The bytes at `url`, with the type its answer says they are.
    async fn typed(&self, url: &str) -> Result<Typed, String> {
        self.within(url, TIMEOUT, MOST).await
    }

    /// The same, if they come in `patience` and are no more than `most`.
    pub(super) async fn within(
        &self,
        url: &str,
        patience: Duration,
        most: u32,
    ) -> Result<Typed, String> {
        match self {
            Self::Network => get_typed(url, patience, most).await,
            #[cfg(test)]
            Self::Canned { answers, .. } => answers
                .get(url)
                .filter(|body| body.len() <= most as usize)
                .map(|body| (body.clone(), None))
                .ok_or_else(|| format!("{url} is not canned")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Web;
    use crate::client::background::wait;

    const URL: &str = "https://news.example/typhoon";

    /// A page is read in the encoding its markup names where its answer
    /// names none.
    #[test]
    fn a_page_is_read_as_its_article_in_the_encoding_it_names() {
        let paragraph = "颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。";
        let html = format!(
            r#"<html><head><meta charset="big5"><title>颱風來襲</title></head><body><article>{}</article></body></html>"#,
            format!("<p>{paragraph}</p>").repeat(4)
        );
        let (bytes, ..) = encoding_rs::BIG5.encode(&html);

        let web = Web::canned(&[(URL, &bytes)]);
        let page = wait(web.page(URL)).expect("it waits").expect("a page");

        assert_eq!(page.book.title, "颱風來襲");
        assert!(page.book.chapters[0].text.contains(paragraph));
    }

    /// A test that forgets to can an address fails, whether or not the
    /// machine it runs on has a network.
    #[test]
    fn the_network_answers_no_test() {
        let answered = wait(Web::Network.get(URL)).expect("it waits");
        let refused = answered.expect_err("no test reaches it");

        assert!(refused.contains("which no test reaches"), "{refused}");
    }
}
