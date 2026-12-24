//! What the system's clipboard holds, read as text.

/// The text on the clipboard.
///
/// # Errors
///
/// Why it could not be read: no clipboard to reach, or nothing on it that
/// is text.
pub fn read() -> Result<String, String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .map_err(|error| error.to_string())
}
