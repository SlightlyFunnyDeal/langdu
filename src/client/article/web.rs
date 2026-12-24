//! What feeds and pages are fetched through.

use std::sync::LazyLock;
use std::time::Duration;

use rust_i18n::t;
use ureq::http::header::CONTENT_TYPE;

use super::{Page, article, charset};

/// Sent in place of the client's own, which some sites refuse outright,
/// and saying nothing about who is reading.
const USER_AGENT: &str = "Mozilla/5.0 (compatible; langdu)";

/// How long a fetch may take, redirects and body included.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The one agent every page and feed is fetched through, which keeps a
/// site's connection for the next fetch from it.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .tls_config(crate::client::tls())
        .build()
        .into()
});

/// What answers an address.
#[derive(Debug, Clone)]
pub enum Web {
    /// The network, which answers nothing in a test build.
    Network,
    /// A body for each address a test gave, and a failure for any other.
    #[cfg(test)]
    Canned(std::sync::Arc<std::collections::HashMap<String, Vec<u8>>>),
}

impl Web {
    /// Answering each address with its body.
    #[cfg(test)]
    pub fn canned(answers: &[(&str, impl AsRef<[u8]>)]) -> Self {
        let answers = answers
            .iter()
            .map(|(url, body)| ((*url).to_owned(), body.as_ref().to_vec()))
            .collect();
        Self::Canned(std::sync::Arc::new(answers))
    }

    /// Fetches the page at `url` and reads the article out of it.
    ///
    /// # Errors
    ///
    /// The page could not be fetched, answered with anything but success, was
    /// for too much of it unreadable in the encoding it names, or held no
    /// article.
    pub fn page(&self, url: &str) -> Result<Page, String> {
        let (bytes, content_type) = self
            .typed(url)
            .map_err(|error| t!("article.unfetchable", url = url, error = error).into_owned())?;
        let html = charset::decoded(&bytes, content_type.as_deref()).map_err(|encoding| {
            t!("article.undecodable", url = url, encoding = encoding).into_owned()
        })?;
        article(&html, url)
    }

    /// The bytes at `url`, which is what a feed is read from.
    ///
    /// # Errors
    ///
    /// The address could not be fetched, or answered with anything but
    /// success; the reason alone, for a caller to say where it was fetching.
    pub fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.typed(url).map(|(bytes, _)| bytes)
    }

    /// The bytes at `url`, with the type its answer says they are.
    fn typed(&self, url: &str) -> Result<(Vec<u8>, Option<String>), String> {
        match self {
            Self::Network => get_typed(url),
            #[cfg(test)]
            Self::Canned(answers) => answers
                .get(url)
                .map(|body| (body.clone(), None))
                .ok_or_else(|| format!("{url} is not canned")),
        }
    }
}

/// The bytes the network has at `url`, with the type its answer says they
/// are.
fn get_typed(url: &str) -> Result<(Vec<u8>, Option<String>), String> {
    // `cfg!`, so that the rest is no dead code to a test build.
    if cfg!(test) {
        return Err(format!("{url} is on the network, which no test reaches"));
    }
    let mut response = AGENT
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| error.to_string())?;
    let content_type = (response.headers().get(CONTENT_TYPE))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let bytes = (response.body_mut().read_to_vec()).map_err(|error| error.to_string())?;
    Ok((bytes, content_type))
}

#[cfg(test)]
mod tests {
    use super::Web;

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

        let page = Web::canned(&[(URL, &bytes)]).page(URL).expect("a page");

        assert_eq!(page.book.title, "颱風來襲");
        assert!(page.book.chapters[0].text.contains(paragraph));
    }

    /// A test that forgets to can an address fails, whether or not the
    /// machine it runs on has a network.
    #[test]
    fn the_network_answers_no_test() {
        let refused = Web::Network.get(URL).expect_err("no test reaches it");

        assert!(refused.contains("which no test reaches"), "{refused}");
    }
}
