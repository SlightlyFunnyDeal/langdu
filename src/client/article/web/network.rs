//! The network itself.

use std::future::{Ready, ready};
use std::sync::LazyLock;
use std::time::Duration;

use ureq::http::header::CONTENT_TYPE;

use super::Typed;

/// Sent in place of the client's own, which some sites refuse outright,
/// and saying nothing about who is reading.
const USER_AGENT: &str = "Mozilla/5.0 (compatible; langdu)";

/// The one agent every page and feed is fetched through, which keeps a
/// site's connection for the next fetch from it.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .tls_config(crate::client::tls())
        .build()
        .into()
});

/// The bytes the network has at `url`, with the type its answer says they
/// are, if they come in `patience` and are no more than `most`: this thread is
/// blocked until it answers.
pub(super) fn get_typed(url: &str, patience: Duration, most: u32) -> Ready<Result<Typed, String>> {
    ready(answered(url, patience, most))
}

fn answered(url: &str, patience: Duration, most: u32) -> Result<Typed, String> {
    // `cfg!`, so that the rest is no dead code to a test build.
    if cfg!(test) {
        return Err(format!("{url} is on the network, which no test reaches"));
    }
    let mut response = AGENT
        .get(url)
        .config()
        .timeout_global(Some(patience))
        .build()
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| error.to_string())?;
    let content_type = (response.headers().get(CONTENT_TYPE))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response.body_mut().with_config().limit(u64::from(most));
    let bytes = body.read_to_vec().map_err(|error| error.to_string())?;
    Ok((bytes, content_type))
}
