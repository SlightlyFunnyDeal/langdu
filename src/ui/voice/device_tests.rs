//! What a device failing leaves on the screen: the voice's error toast,
//! read off a composed frame.

use crate::client::device::{device_full, device_lost, lost_message};
use crate::client::voice::VoiceKind;

use crate::ui::test_harness::{headless_app, read_text, settle, speech_double};
use plurimus::testing::composed_frame;

/// A device that has failed does not recover, so the voice stops and
/// its toast says what to do about it rather than reporting that
/// a thread went away, which is not something a reader can act on.
#[test]
fn a_lost_device_stops_the_voice_and_says_why() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    speech_double(&app).loaded(24_000);
    settle(&mut app);

    // The order the thread reports in: the row that was being spoken
    // fails first, and the voice going is what follows it.
    let double = speech_double(&app);
    double.spoke_badly("今天天氣很好。", &device_full());
    double.lost(&device_lost());
    settle(&mut app);
    settle(&mut app);

    // What tells the two apart, both opening by naming the memory.
    // Its head alone: this line runs out before the flag is named.
    let frame = composed_frame(&app);
    assert!(frame.contains("請 減"), "{frame}");
}

/// Reducing the flag is what the reader can do about a wide pass and
/// is no answer at all to one sentence, the batch being one already.
/// The voice's error toast wraps at two thirds of the screen, so a
/// message composed rather than written out has to still be legible when
/// it gets there.
#[test]
fn what_one_long_sentence_cost_reaches_the_reader() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    speech_double(&app).loaded(24_000);
    settle(&mut app);

    let double = speech_double(&app);
    double.spoke_badly("今天天氣很好。", &device_full());
    double.lost(&lost_message(1, 132, VoiceKind::Qwen3));
    settle(&mut app);
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("132"), "{frame}");
}
