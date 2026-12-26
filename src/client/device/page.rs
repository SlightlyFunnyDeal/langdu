//! The graphics device in a page of a browser, where the one voice computes on
//! the CPU.

use burn::prelude::Device;

/// None.
///
/// # Errors
///
/// Always.
pub fn graphics() -> Result<&'static (Device, ()), String> {
    Err("a page computes on no graphics device".to_owned())
}
