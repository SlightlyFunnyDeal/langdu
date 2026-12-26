//! The clipboard in a page of a browser, which hands its text over only when
//! the reader pastes it.

/// Nothing: a page may not look.
///
/// # Errors
///
/// Always.
pub fn read() -> Result<String, String> {
    Err("a page may not read the clipboard".to_owned())
}
