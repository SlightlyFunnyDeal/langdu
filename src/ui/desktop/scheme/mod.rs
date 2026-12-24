//! Light or dark as the desktop prefers it, which is what the window's
//! `auto` look comes to.

#[cfg(target_os = "linux")]
mod portal;
#[cfg(any(test, not(target_os = "linux")))]
mod reported;

#[cfg(target_os = "linux")]
pub use self::portal::{ask, plugin};
#[cfg(not(target_os = "linux"))]
pub use self::reported::plugin;
