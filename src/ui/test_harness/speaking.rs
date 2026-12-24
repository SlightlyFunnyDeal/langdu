//! The stand-in for the voice's thread, and the answers it gives.

use bevy_app::App;

use super::SAMPLE_RATE;
use crate::common::batch::Batch;
use crate::ui::voice::speech::SpeechDouble;

/// The same app, with the checkpoints answered for: what a test about
/// reading aloud needs, since none are loaded here.
pub fn voiced(mut app: App) -> App {
    speech_double(&app).loaded(SAMPLE_RATE);
    app.update();
    app
}

/// The stand-in for the synthesis thread.
pub fn speech_double(app: &App) -> &SpeechDouble {
    app.world().resource::<SpeechDouble>()
}

/// Answers whatever the thread was asked for, if it was asked anything,
/// and ticks.
///
/// A batch of either kind, answered the way the thread would answer it, so
/// a test drives the queue without caring which model it asked.
pub fn answer_speech(app: &mut App) {
    let double = speech_double(app);
    match double.asked() {
        Some(Batch::Speak(sentences)) => {
            for sentence in sentences {
                double.spoke(&sentence, 1.0);
            }
        }
        Some(Batch::Translate(asked)) => {
            for row in asked {
                double.translated(&row, &fixture_english(&row));
            }
        }
        Some(Batch::Retranslate(asked)) => {
            for row in asked {
                double.translated(&row, &fixture_english_again(&row));
            }
        }
        None => (),
    }
    app.update();
}

/// What the stand-in translator answers with.
///
/// Plain ASCII rather than the sentence itself, so that finding it on the
/// screen is finding what the pane drew rather than what the page was
/// already showing, and it names the sentence's length so two answers are
/// told apart.
pub fn fixture_english(sentence: &str) -> String {
    format!("english of {} characters", sentence.chars().count())
}

/// What it answers with a sentence asked for again.
pub fn fixture_english_again(sentence: &str) -> String {
    format!("another {}", fixture_english(sentence))
}
