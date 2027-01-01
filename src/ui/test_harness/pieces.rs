//! Agreeing to a download or to a destructive question, and answering a
//! download as its thread would.

use std::path::{Path, PathBuf};

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::client::shelf::{Staged, stage};

use super::{fixture_cedict, is_asking, settle, speech_double, temp_dir};
use crate::ui::book::pieces::{PieceDouble, Pieces, Said};
use crate::ui::reading::welcome::Equipment;
use crate::ui::voice::voicing::Voicing;
use plurimus::testing::press_key;

/// Qwen3's weights where the session reads it from.
pub fn with_qwen3_fetched(app: &mut App, name: &str) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::create_dir_all(&dir).expect("the voice's directory");
    std::fs::write(dir.join("model.safetensors"), b"").expect("the weights");
    app.world_mut()
        .resource_mut::<Voicing>()
        .fetched_at(dir.clone());
    dir
}

/// Takes the voice away, its thread ended as one that found none ends.
pub fn without_voice(app: &mut App) {
    speech_double(app).failed("no such directory");
    app.world_mut().resource_mut::<Equipment>().voice.is_present = false;
    settle(app);
}

/// Takes the translator away.
pub fn without_translator(app: &mut App) {
    speech_double(app).translator_lost("no such directory");
    app.world_mut()
        .resource_mut::<Equipment>()
        .translator
        .is_present = false;
    settle(app);
}

/// Agrees to what is asked, if anything is.
pub fn agree(app: &mut App) {
    settle(app);
    if is_asking(app) {
        settle(app);
        press_key(app, Key::Enter);
        settle(app);
    }
}

/// Answers the question standing with its primary button, one Tab from
/// the cancel button that holds the keyboard once a destructive question
/// is up.
pub fn confirm(app: &mut App) {
    settle(app);
    press_key(app, Key::Tab);
    press_key(app, Key::Enter);
    settle(app);
}

/// The oldest download started and not yet taken.
pub fn fetch_started(app: &App) -> Option<PieceDouble> {
    app.world().resource::<Pieces>().reach().taken()
}

/// Agrees to what is asked and says `percent` of it has arrived.
pub fn arriving(app: &mut App, percent: u8) -> PieceDouble {
    agree(app);
    let double = fetch_started(app).expect("it was agreed to");
    let heard = double.says.send(Said::Arriving(percent));
    heard.expect("the app hears it");
    settle(app);
    double
}

/// Says a fetch ended as `ended`, and ticks twice for what follows from it.
pub fn fetch_ended(app: &mut App, double: &PieceDouble, ended: Result<Option<Staged>, String>) {
    double
        .says
        .send(Said::Ended(ended))
        .expect("the app hears it");
    settle(app);
    settle(app);
}

/// The small CC-CEDICT, staged in `dir` as the thread stages one, as `name`.
pub fn staged_dictionary(dir: &Path, name: &str) -> Staged {
    stage(&[fixture_cedict()], Some(name), dir).expect("it compiles")
}
