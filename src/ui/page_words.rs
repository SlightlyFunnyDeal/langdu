//! What a page of a browser says in its own bar and its About box, by the
//! names the elements of `web/index.html` go by.

use std::borrow::Cow;

use rust_i18n::t;

/// Every name.
const IDS: [&str; 21] = [
    "open",
    "about",
    "install",
    "about-title",
    "about-page",
    "about-kept",
    "about-version",
    "about-install",
    "install-langdu",
    "close",
    "here",
    "installed",
    "yes",
    "no",
    "has-dictionary",
    "has-voices",
    "has-dictionaries",
    "has-english",
    "has-news",
    "open-sites",
    "has-saving",
];

/// Each name, and what is said there in `locale`.
pub fn said(locale: &str) -> impl Iterator<Item = (&'static str, Cow<'static, str>)> {
    IDS.into_iter()
        .map(move |id| (id, t!(format!("page.{id}"), locale = locale)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use dom_query::Document;

    use super::said;

    /// The page carries its English for the moment before the program has
    /// loaded: the catalogue's, word for word, and no name it does not say.
    #[test]
    fn the_page_is_written_as_the_catalogue_says_it() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("web/index.html");
        let page = Document::from(std::fs::read_to_string(file).expect("the page"));
        let mut written: BTreeMap<String, String> = BTreeMap::new();
        for node in &page.select("[data-say]") {
            let id = node.attr("data-say").expect("a name").to_string();
            let text = node.text().to_string();
            let before = written.insert(id.clone(), text.clone());
            assert!(before.is_none_or(|before| before == text), "{id}");
        }

        let said = said("en").map(|(id, text)| (id.to_owned(), text.into_owned()));
        assert_eq!(written, said.collect());
    }
}
