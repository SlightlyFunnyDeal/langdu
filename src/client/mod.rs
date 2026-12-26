//! What every frontend shares that is not UI: opening the dictionary and
//! a book, the caches of what was spoken and translated, the voice thread,
//! and the session's paths and log.
//!
//! Free of any UI framework, so a frontend wraps these in whatever it runs
//! on, and work with no screen at all - an export - drives them directly.

pub mod article;
#[cfg_attr(target_arch = "wasm32", path = "background/page.rs")]
pub mod background;
pub mod cache;
pub mod card;
#[cfg_attr(target_arch = "wasm32", path = "clipboard/page.rs")]
pub mod clipboard;
pub mod device;
pub mod export;
pub mod fetch;
#[cfg_attr(target_arch = "wasm32", path = "files/page.rs")]
pub(crate) mod files;
#[cfg(test)]
pub mod fixtures;
pub mod kept;
#[cfg(not(target_arch = "wasm32"))]
pub mod log;
pub mod news;
pub mod open;
pub mod paths;
pub mod queue;
pub mod recordings;
pub mod session;
pub mod settings;
pub mod shelf;
pub mod voice;
pub mod wake;
pub mod words;

/// The TLS every fetch speaks: rustls on `ring`, as the agent is given no
/// provider of its own.
#[cfg(not(target_arch = "wasm32"))]
#[expect(
    deprecated,
    reason = "ring has no post-quantum key exchange; aws-lc, which has, is a C build under an OpenSSL licence"
)]
fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .build()
}
