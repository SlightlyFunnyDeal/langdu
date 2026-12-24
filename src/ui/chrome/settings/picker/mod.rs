//! The voice picker, over the settings: every voice's speakers in one
//! list, narrowed by what is typed, one picked to read from then on.
//!
//! While it stands the reading holds and the queue asks the voice nothing,
//! so a pick is heard as soon as the voice is free; closing it reads on
//! from the start of the sentence it held on, in whichever voice is then
//! reading.

mod rows;
mod sampling;
#[cfg(test)]
mod tests;

use crate::client::voice::VoiceKind;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{
    Commands, Component, Entity, On, Query, Ref, Remove, Res, ResMut, Resource, With,
};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_core::text::Line;
use plurimus::text::TextInput;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::book::pieces::{Pieces, WantPiece};
use crate::ui::chrome::form::placeholder;
use crate::ui::chrome::keys::{Holder, HoldsKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::pick_clicked;
use crate::ui::chrome::overlay::{
    CloseOverlay, ListRows, ListTop, Pick, Skipped, Standing, columns, rows_in_view, shared,
    spawn_input_list,
};
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::queue::jobs::Jobs;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::transport::Voice;
use crate::ui::voice::voicing::{SwitchVoice, Voicing};
pub use rows::{Offered, Supply, VoiceRow, voice_rows};
use rows::{description_of, heading_with, skipped};
pub use sampling::{Sampling, follow_pick, sound_samples};

/// What a speaker row is set in by, under its voice's heading.
const INDENT: &str = "  ";

/// The cells a speaker's name takes, the longest with room after it.
const NAME_CELLS: usize = 10;

/// What marks the speaker reading now.
const CURRENT: &str = "✓";

/// The picker's root; the filter and the list are its children.
#[derive(Component, Debug, Default)]
pub struct VoicesRoot;

/// The line a filter is typed into.
#[derive(Component, Debug)]
pub struct VoicesInput;

/// The list under it.
#[derive(Component, Debug)]
pub struct VoicesRows;

/// Asks for the picker, which the settings' voice row does.
#[derive(Message, Debug, Clone, Copy)]
pub struct OpenVoices;

/// Asks to read with the speaker in hand, once the list is what was typed.
#[derive(Message, Debug, Clone, Copy)]
pub struct PickVoice;

/// What the picker is showing: what it was opened over, what has been
/// typed, the rows that leaves, and the sentence to read on from as it
/// closes.
#[derive(Debug, Default, Resource)]
pub struct Picker {
    offered: Option<Offered>,
    line: String,
    rows: Vec<VoiceRow>,
    resumes: Option<usize>,
}

impl Picker {
    /// The rows listed, which is what a test reads.
    #[cfg(test)]
    pub fn rows(&self) -> &[VoiceRow] {
        &self.rows
    }
}

/// Everything opening the picker reaches: the overlay, the voice it lists
/// against, the reading it holds and the pass it puts down.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    commands: Commands<'w, 's>,
    standing: Standing<'w, 's, VoicesRoot>,
    picker: ResMut<'w, Picker>,
    voicing: Res<'w, Voicing>,
    pieces: Res<'w, Pieces>,
    voice: Voice<'w>,
    speech: Res<'w, Speech>,
    jobs: ResMut<'w, Jobs>,
}

/// Opens the picker once asked.
pub fn open_voices(mut asked: MessageReader<OpenVoices>, mut opening: Opening) {
    if asked.read().count() > 0 {
        opening.open();
    }
}

impl Opening<'_, '_> {
    fn open(&mut self) {
        let commands = &mut self.commands;
        let Some(inside) = self.standing.open(commands, t!("voices.title"), shared()) else {
            return;
        };
        let offered = offered(&self.voicing, &self.pieces);
        let rows = voice_rows(&offered, "");
        let skipped = skipped(&rows);
        let current = rows.iter().position(|row| {
            matches!(
                row,
                VoiceRow::Speaker {
                    is_current: true,
                    ..
                }
            )
        });
        let pick = current.map_or_else(
            || Pick::first_past(rows.len(), &skipped),
            |at| Pick::first_of(rows.len()).picking(at),
        );
        let parts = (
            (
                VoicesInput,
                HoldsKeys(Holder::Voices),
                placeholder(&t!("voices.hint")),
            ),
            (VoicesRows, pick, skipped),
        );
        let (_, list) = spawn_input_list(commands, inside, parts);
        commands.entity(list).observe(pick_clicked);
        *self.picker = Picker {
            offered: Some(offered),
            line: String::new(),
            rows,
            resumes: self.hold_reading(),
        };
        self.speech.abandon_pass();
        self.jobs.interrupt();
    }

    /// Holds a reading that sounds, answering with where it held.
    fn hold_reading(&mut self) -> Option<usize> {
        let sentence = self
            .voice
            .reading_from()
            .filter(|_| !self.voice.is_paused())?;
        self.voice.pause();
        Some(sentence)
    }
}

/// Which voices are there, and who reads now.
fn offered(voicing: &Voicing, pieces: &Pieces) -> Offered {
    let voice = voicing.voice();
    Offered {
        supplies: VoiceKind::ALL.map(|kind| Supply::of(kind, voicing, pieces)),
        current: (voice, voice.speaker_number(voicing.speaker())),
    }
}

/// Narrows the list to what has been typed, the pick back on its first
/// speaker, and says anew how each voice stands as one arrives.
pub fn track_voices(
    inputs: Query<&TextInput, With<VoicesInput>>,
    mut lists: Query<(&mut Pick, &mut Skipped), With<VoicesRows>>,
    mut picker: ResMut<Picker>,
    (voicing, pieces): (Res<Voicing>, Res<Pieces>),
) {
    let (Some(typed), Some(before)) = (inputs.iter().next(), picker.offered) else {
        return;
    };
    let is_typed = picker.line != typed.value();
    let offered = if pieces.is_changed() {
        self::offered(&voicing, &pieces)
    } else {
        before
    };
    if !is_typed && offered == before {
        return;
    }
    picker.offered = Some(offered);
    picker.rows = voice_rows(&offered, typed.value());
    if !is_typed {
        return;
    }
    typed.value().clone_into(&mut picker.line);
    for (mut pick, mut skips) in &mut lists {
        *skips = skipped(&picker.rows);
        pick.set_if_neq(Pick::first_past(picker.rows.len(), &skips));
    }
}

/// Keeps the list showing what is listed, building only the rows in view.
pub fn show_voices(
    picker: Res<Picker>,
    look: Look,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, Ref<Pick>), With<VoicesRows>>,
) {
    let Ok((mut widget, area, mut top, pick)) = lists.single_mut() else {
        return;
    };
    if !picker.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let area = fixed(*area);
    let theme = look.theme();
    let lines = rows_in_view(&mut top, *pick, area.height, theme.picked, |at| {
        line_for(picker.rows[at], area.width, &theme)
    });
    *widget = ListRows::widget(lines, Line::styled(t!("voices.nothing-matches"), theme.doc));
}

/// One row: a voice's heading, or a speaker, dimmed where they cannot be
/// picked.
fn line_for(row: VoiceRow, width: u16, theme: &Theme) -> Line<'static> {
    match row {
        VoiceRow::Model { voice, supply } => {
            Line::styled(heading_with(voice, supply), theme.heading)
        }
        VoiceRow::Speaker {
            speaker,
            is_current,
            ..
        } => {
            let text = format!("{:<NAME_CELLS$}{}", speaker.name, description_of(&speaker));
            let mark = if is_current { CURRENT } else { "" };
            let line = Line::raw(columns(INDENT, &text, mark, width));
            if row.is_pickable() {
                line
            } else {
                line.style(theme.unavailable)
            }
        }
    }
}

/// Asks for the speaker in hand, for [`settle_pick`] to read with.
///
/// Not picked here: a key runs its command before what was typed with it
/// in one burst has reached the field, let alone narrowed the list.
pub fn pick_voice(_: In<Args>, mut asked: MessageWriter<PickVoice>) -> Outcome {
    asked.write(PickVoice);
    Outcome::Done
}

/// Reads with the speaker picked once asked, or asks for their voice to be
/// downloaded to read with them then, and closes the picker.
pub fn settle_pick(
    mut asked: MessageReader<PickVoice>,
    (picker, lists): (Res<Picker>, Query<&Pick, With<VoicesRows>>),
    roots: Query<Entity, With<VoicesRoot>>,
    (mut pieces, mut switches, mut wants): (
        ResMut<Pieces>,
        MessageWriter<SwitchVoice>,
        MessageWriter<WantPiece>,
    ),
    mut commands: Commands,
) {
    if asked.read().count() == 0 {
        return;
    }
    let in_hand = lists
        .iter()
        .next()
        .and_then(|pick| picker.rows.get(pick.at()));
    let Some(VoiceRow::Speaker {
        voice,
        speaker,
        supply,
        ..
    }) = in_hand.copied().filter(|row| row.is_pickable())
    else {
        return;
    };
    let pick = SwitchVoice {
        voice,
        speaker: speaker.name.to_owned(),
    };
    if supply == Supply::Here {
        pieces.forget_wish();
        switches.write(pick);
    } else {
        wants.write(WantPiece {
            what: voice.fetchable(),
            wish: Some(pick),
        });
    }
    for root in &roots {
        commands.trigger(CloseOverlay { entity: root });
    }
}

/// Puts the samples down, and reads on from the start of the sentence
/// held as the picker opened.
pub fn resume_on_close(
    _: On<Remove<VoicesRoot>>,
    (mut picker, mut sampling, speech): (ResMut<Picker>, ResMut<Sampling>, Res<Speech>),
    mut voice: Voice,
) {
    picker.offered = None;
    // The queue held, a pass in flight is a sample's.
    speech.abandon_pass();
    if sampling.put_down() {
        voice.restart();
    }
    if let Some(sentence) = picker.resumes.take() {
        voice.seek(Some(sentence));
    }
}
