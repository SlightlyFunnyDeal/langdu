//! What this reader currently offers a command, as a resource.
//!
//! The question itself is shared, so what is here is the snapshot the
//! world keeps and the system that refreshes it - written through a
//! comparison rather than unconditionally, so a frame that changed nothing
//! does not mark what reads it for rebuilding.

use std::ops::Deref;

use crate::common::command::CommandContext;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Query, Res, ResMut, Resource, With};

use crate::ui::book::opened::Opened;
use crate::ui::chrome::open::PasteOverlay;
use crate::ui::reading::state::Reading;
use crate::ui::voice::speech::{Speech, VoiceState};
use crate::ui::voice::transport::Transport;

/// The reader state a command's requirements are checked against.
#[derive(Debug, Default, PartialEq, Eq, Resource)]
pub struct Available(CommandContext);

impl Deref for Available {
    type Target = CommandContext;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Keeps the snapshot current.
pub fn refresh_context(
    (opened, reading, transport): (Res<Opened>, Res<Reading>, Res<Transport>),
    importing: Query<(), With<PasteOverlay>>,
    speech: Res<Speech>,
    mut available: ResMut<Available>,
) {
    available.set_if_neq(Available(CommandContext {
        is_open: opened.chapter().is_some(),
        has_text: !reading.document().sentences().is_empty(),
        is_reading: transport.is_reading(),
        is_importing: !importing.is_empty(),
        has_translator: speech.translator().is_usable(),
        // A voice still loading is one there is, since a job queued
        // against it waits rather than failing.
        has_voice: !matches!(speech.state(), VoiceState::Failed(_)),
    }));
}
