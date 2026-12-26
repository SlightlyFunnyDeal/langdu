//! The network itself.

use std::future::{Ready, ready};
use std::sync::LazyLock;
use std::time::Duration;

use ureq::http::header::CONTENT_TYPE;

use super::Typed;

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

/// The bytes the network has at `url`, with the type its answer says they
/// are: this thread is blocked until it answers.
pub(super) fn get_typed(url: &str) -> Ready<Result<Typed, String>> {
    ready(answered(url))
}

fn answered(url: &str) -> Result<Typed, String> {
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
