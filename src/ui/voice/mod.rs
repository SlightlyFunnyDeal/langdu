//! Making sound and playing it: the synthesis thread, what it has already
//! said, and the reading that carries it through a text.

pub mod cache;
pub mod clearing;
pub mod discard;
pub mod drills;
pub mod feeding;
pub mod following;
pub mod playback;
pub mod resting;
pub mod speech;
pub mod speed;
pub mod timeline;
pub mod transport;
pub mod voicing;

#[cfg(test)]
mod device_tests;
