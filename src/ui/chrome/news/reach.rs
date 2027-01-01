//! How the news is reached: what fetches a feed or a page, and where what is
//! kept of the news lives between sessions.

use std::path::{Path, PathBuf};

use crate::client::article::Web;
use crate::client::news::Bodies;
use bevy_ecs::prelude::Resource;

/// The directory under the cache each feed's last body is kept in.
const BODIES: &str = "news";

/// The file under the data directory the opened items are kept in.
const SEEN: &str = "news/seen";

/// The file under the data directory the articles saved for later are
/// listed in.
const LATER: &str = "news/later";

/// What a session reaches the news through, and every page it opens or saves.
#[derive(Resource, Debug, Clone)]
pub struct NewsReach {
    web: Web,
    pub(super) bodies: Option<Bodies>,
    pub(super) seen: Option<PathBuf>,
    pub(super) later: Option<PathBuf>,
}

impl NewsReach {
    /// Through the network, keeping each feed's last body under the cache
    /// directory, and the items opened and the articles saved for later
    /// under the data directory, where either is kept at all.
    #[must_use]
    pub fn online(cache_dir: Option<&Path>, data_dir: Option<&Path>) -> Self {
        Self {
            web: Web::Network,
            bodies: cache_dir.map(|dir| Bodies::at(dir.join(BODIES))),
            seen: data_dir.map(|dir| dir.join(SEEN)),
            later: data_dir.map(|dir| dir.join(LATER)),
        }
    }

    /// What a feed and a page are fetched through.
    #[must_use]
    pub const fn web(&self) -> &Web {
        &self.web
    }

    /// Reaching nothing and keeping nothing, which a headless test starts
    /// from so that no test fetches anything or touches a reader's files.
    #[cfg(test)]
    #[must_use]
    pub fn offline() -> Self {
        Self::canned(&[] as &[(&str, &str)])
    }

    /// Answering each address in `answers` with its body and anything else
    /// with a failure, keeping nothing.
    #[cfg(test)]
    #[must_use]
    pub fn canned(answers: &[(&str, impl AsRef<[u8]>)]) -> Self {
        Self {
            web: Web::canned(answers),
            bodies: None,
            seen: None,
            later: None,
        }
    }
}
