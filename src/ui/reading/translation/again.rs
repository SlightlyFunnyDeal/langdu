//! Asking for a sentence's English again, where the first answer reads
//! wrong: a translator picks its likeliest answer, so the same question
//! asked the same way would come back the same.

use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::In;
use rust_i18n::t;

use super::{Opening, sentence_in_hand, want_english};
use crate::common::command::{Args, Outcome};
use crate::ui::queue::jobs::Jobs;
use crate::ui::reading::navigate::Focused;
use crate::ui::voice::cache::TranslationCache;
use crate::ui::voice::transport::Transport;

/// Asks again for the English of the sentence in hand, and opens the pane
/// it is shown in. The English it has stands until the new one lands. A
/// sentence with none is asked for as opening the pane asks, there being
/// nothing to replace.
pub fn retranslate_sentence(
    _: In<Args>,
    mut opening: Opening,
    focused: Focused,
    transport: Res<Transport>,
    (translations, mut jobs): (Res<TranslationCache>, ResMut<Jobs>),
) -> Outcome {
    let Some(sentence) = sentence_in_hand(&focused, &transport) else {
        return Outcome::refused(t!("retranslate.no-sentence"));
    };
    if !opening.pane.is_open {
        opening.pane.is_open = true;
    }
    opening.scrolled.offset = 0;
    if translations.holds(sentence) {
        jobs.retranslate(sentence);
    } else {
        opening.commands.run_system_cached(want_english);
    }
    Outcome::Done
}
