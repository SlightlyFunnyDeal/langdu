//! What feeds and pages are fetched through.

#[cfg_attr(target_arch = "wasm32", path = "web/page.rs")]
mod network;

use rust_i18n::t;

use self::network::get_typed;
use super::{Page, article, charset};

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
