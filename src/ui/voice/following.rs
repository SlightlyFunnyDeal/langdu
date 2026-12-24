//! Who owns the page while a voice reads.
//!
//! Two things turn the page: the reader, and the voice they are listening
//! to. The reader wins, because looking ahead is not something a reading
//! should undo — but only until the voice reaches the page they are on,
//! after which following it again is what they wanted anyway.

use bevy_ecs::prelude::{Res, ResMut, Resource};

use crate::ui::reading::page::{Pages, View};
use crate::ui::reading::state::Reading;
use crate::ui::voice::playback::{Playing, Progress};
use crate::ui::voice::timeline::Spoken;

/// Whether the page is the voice's to turn.
#[derive(Debug, Default, Resource)]
pub struct Following {
    /// The page the voice last turned to. Any other page on screen is the
    /// reader's doing, which is what makes this the question to ask.
    turned_to: Option<usize>,
    /// Whether the reader has taken the page.
    taken: bool,
}

impl Following {
    /// Whether the page on screen is the one the voice last turned to.
    pub fn is_showing(&self, view: &View) -> bool {
        self.turned_to == Some(view.index())
    }

    /// Gives the page back to the voice.
    pub const fn follow_again(&mut self) {
        self.taken = false;
        self.turned_to = None;
    }
}

/// Keeps the page under the voice, unless the reader has taken it.
///
/// Which page is on screen answers who moved it, rather than which key was
/// pressed: a paging key can be refused — it scrolls a definition while one
/// is open — and an arrow can move the focus without leaving the page.
/// Neither is taking the page, and neither should stop a reading following
/// its own text.
///
/// A picture rested on is where the voice is while it does.
pub fn follow_voice(
    (spoken, playing, progress): (Res<Spoken>, Res<Playing>, Res<Progress>),
    (reading, pages): (Res<Reading>, Res<Pages>),
    mut following: ResMut<Following>,
    mut view: ResMut<View>,
) {
    let spoken_on = spoken
        .word()
        .or_else(|| spoken.sentence())
        .and_then(|reached| pages.holding(reached.start));
    let picture = playing
        .picture_at(progress.reached())
        .and_then(|shown| shown.page(&reading, &pages, spoken_on));
    let Some(page) = picture.or(spoken_on) else {
        return;
    };
    if following
        .turned_to
        .is_some_and(|turned| turned != view.index())
    {
        following.taken = true;
    }
    if following.taken {
        if page != view.index() {
            return;
        }
        following.taken = false;
    }
    if page != view.index() {
        view.turn_to(page);
    }
    if !following.is_showing(&view) {
        following.turned_to = Some(view.index());
    }
}
