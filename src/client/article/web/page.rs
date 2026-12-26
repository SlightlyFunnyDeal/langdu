//! The network from a page of a browser, which lets it read no site but its own
//! unless that site allows it.

use std::future::{Ready, ready};

use super::Typed;

/// Nothing: no command of a page's asks for an address.
///
/// # Errors
///
/// Always.
pub(super) fn get_typed(url: &str) -> Ready<Result<Typed, String>> {
    ready(Err(format!("{url} is not a page's to read")))
}
