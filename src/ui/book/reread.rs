//! The reader built again from the dictionaries as they stand, when one is
//! enabled, disabled, removed, imported or downloaded, and swapped in once
//! it is ready: the old one answers until then, the open text is read again
//! through the new one, and the focus stays on its word.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::client::shelf::{Shelved, listed, load_reader};
use crate::reader::Reader;
use crate::ui::book::library::Landing;
use crate::ui::built_in_instead;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::Owed;
use crate::ui::reading::navigate::Focus;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::voicing::Voicing;

/// What a rebuild reads by, fixed at start: the CC-CEDICT named there, and
/// the cache the one built in is kept compiled in.
#[derive(Debug, Clone, Default)]
pub struct RereadFrom {
    /// The CC-CEDICT file named, if one was.
    pub cedict: Option<PathBuf>,
    /// Where the CC-CEDICT built in is kept compiled; none keeps it nowhere.
    pub cache: Option<PathBuf>,
}

/// Which rows a reader is built from: the enabled ones, by name and file,
/// their order aside, since a reader is told the order as it is asked.
type Built = Vec<(String, Option<String>)>;

/// A reader being built on a thread, from these rows.
type Running = (Built, Owed<Result<(Reader, Vec<String>), String>>);

/// The rows the reader in use was built from, and a rebuild under way.
#[derive(Resource)]
pub struct Rebuilding {
    from: RereadFrom,
    built: Built,
    running: Option<Running>,
}

impl Rebuilding {
    /// Reading by `from`, the reader in use built from `shelf`.
    #[must_use]
    pub fn new(from: RereadFrom, shelf: &[Shelved]) -> Self {
        Self {
            from,
            built: built_from(shelf),
            running: None,
        }
    }

    /// Starts building a reader from `rows`, their dictionaries in `dir`.
    ///
    /// # Errors
    ///
    /// No thread could be started to build it on.
    fn start(&mut self, rows: &[Shelved], dir: PathBuf) -> std::io::Result<()> {
        let built = built_from(rows);
        let rows = rows.to_vec();
        let from = self.from.clone();
        let owed = Owed::spawn("dictionaries", move || {
            let load =
                |cedict: Option<&Path>| load_reader(cedict, &rows, &dir, from.cache.as_deref());
            // A named CC-CEDICT that will not read gives way to the one
            // built in, as a window's start does.
            match load(from.cedict.as_deref()) {
                Err(why) if from.cedict.is_some() => built_in_instead(&why, load),
                read => read,
            }
        })?;
        self.running = Some((built, owed));
        Ok(())
    }
}

/// The rows a reader built from `shelf` reads.
fn built_from(shelf: &[Shelved]) -> Built {
    let mut built: Built = listed(shelf.to_vec())
        .into_iter()
        .filter(|row| row.is_enabled)
        .map(|row| (row.name, row.file))
        .collect();
    built.sort();
    built
}

/// What swapping a rebuilt reader in reaches.
#[derive(SystemParam)]
pub struct Swapping<'w> {
    reading: ResMut<'w, Reading>,
    focus: Res<'w, Focus>,
    landing: ResMut<'w, Landing>,
    voicing: ResMut<'w, Voicing>,
    speech: ResMut<'w, Speech>,
    toasts: ResMut<'w, Toasts>,
}

impl Swapping<'_> {
    /// Puts `reader` in use, the text read again through it and the focus
    /// left on the byte it was on, and says what was left out of it.
    fn swap(&mut self, reader: Reader, left_out: Vec<String>) {
        let at = self.focus.word(&self.reading).map_or(0, |word| word.start);
        let reader = Arc::new(reader);
        self.reading.reread(Arc::clone(&reader));
        *self.landing = Landing::At(at);
        self.speech.reread(Arc::clone(&reader));
        self.voicing.reread(reader);
        self.toasts.say(t!("dictionaries.in-use"));
        for why in left_out {
            self.toasts.warn(why);
        }
    }
}

/// Builds the reader again when the dictionaries it reads change, and puts
/// it in use once it is built, unless they changed again meanwhile, when
/// it is built once more from the list as it stands.
pub fn rebuild_reader(
    preferences: Res<Preferences>,
    mut rebuilding: ResMut<Rebuilding>,
    mut swapping: Swapping,
) {
    let ended = match rebuilding.running.as_ref().map(|(_, owed)| owed.heard()) {
        Some(Err(TryRecvError::Empty)) => return,
        None if !preferences.is_changed() => return,
        ended => ended,
    };
    let shelf = &preferences.settings().dictionaries;
    let wanted = built_from(shelf);
    if let Some((built, _)) = rebuilding.running.take()
        && let Some(ended) = ended
        && built == wanted
    {
        rebuilding.built = built;
        match ended {
            Ok(Ok((reader, left_out))) => swapping.swap(reader, left_out),
            Ok(Err(why)) => swapping.toasts.warn(why),
            // Only a panic hangs the thread up without a word.
            Err(_) => swapping.toasts.warn(t!("dictionaries.rebuild-failed")),
        }
        return;
    }
    if wanted != rebuilding.built
        && let Err(why) = rebuilding.start(shelf, preferences.dictionaries_dir().to_owned())
    {
        tracing::warn!("{why}");
        swapping.toasts.warn(t!("dictionaries.rebuild-failed"));
    }
}

#[cfg(test)]
mod tests;
