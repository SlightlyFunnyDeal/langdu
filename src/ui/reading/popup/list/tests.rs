use bevy_app::App;
use bevy_input::keyboard::Key;

use super::CardListRoot;
use crate::ui::chrome::dictionaries::DictionariesRoot;
use crate::ui::chrome::keys::Holder;
use crate::ui::reading::popup::Popup;
use crate::ui::test_harness::{click_at, drawn_cell, holder, is_open, popup, read_text, settle};
use plurimus::testing::{character, composed_frame, press_key};

/// The card open on 好, which CC-CEDICT and a second dictionary hold.
fn card_on_good() -> App {
    let mut app = crate::ui::test_harness::headless_app_over(
        crate::client::fixtures::fixture_shelved_reader(),
        None,
        crate::ui::test_harness::fixture_session(None),
    );
    read_text(&mut app, "好");
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    settle(&mut app);
    app
}

/// Opens the list with a click on the name on the card's foot.
fn open_list(app: &mut App) {
    let (x, y) = drawn_cell(app, "C");
    click_at(app, x, y);
    settle(app);
    settle(app);
}

/// A click on the name opens the list over the card, rising from its foot,
/// the card's own dictionary marked, and the list holds the keyboard.
#[test]
fn a_click_on_the_name_opens_the_list_above_the_foot() {
    let mut app = card_on_good();
    let card = popup(&mut app).expect("the card is open");
    open_list(&mut app);

    assert!(is_open::<CardListRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::CardList);
    let frame = composed_frame(&app);
    assert!(frame.contains("› CC-CEDICT"), "{frame}");
    let (_, row) = drawn_cell(&app, "›");
    assert!(
        row < card.bottom() - 1,
        "the list is not above the foot: {frame}"
    );
}

/// ↓ and Enter switch the card to the dictionary picked, and close the
/// list, handing the keyboard back.
#[test]
fn enter_switches_the_card_to_the_dictionary_picked() {
    let mut app = card_on_good();
    open_list(&mut app);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    settle(&mut app);

    assert!(!is_open::<CardListRoot>(&mut app));
    assert!(is_open::<Popup>(&mut app), "the card closed with the list");
    let frame = composed_frame(&app);
    assert!(frame.contains("2/2"), "{frame}");
    assert!(frame.contains("fine, said the added one"), "{frame}");
}

/// A click on a dictionary in the list switches the card to it.
#[test]
fn a_click_on_a_dictionary_switches_the_card_to_it() {
    let mut app = card_on_good();
    open_list(&mut app);
    let (x, y) = drawn_cell(&app, "字");
    click_at(&mut app, x, y);
    settle(&mut app);
    settle(&mut app);

    assert!(!is_open::<CardListRoot>(&mut app));
    let after = composed_frame(&app);
    assert!(after.contains("2/2"), "{after}");
}

/// Esc closes the list and leaves the card as it was.
#[test]
fn esc_closes_the_list_and_leaves_the_card() {
    let mut app = card_on_good();
    open_list(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_open::<CardListRoot>(&mut app));
    assert!(is_open::<Popup>(&mut app));
    assert!(composed_frame(&app).contains("1/2"));
    press_key(&mut app, character('d'));
    settle(&mut app);
    assert!(
        composed_frame(&app).contains("2/2"),
        "the card's keys came back"
    );
}

/// The list's last row opens the Dictionaries tab, the list closing.
#[test]
fn its_last_row_opens_the_dictionaries() {
    let mut app = card_on_good();
    open_list(&mut app);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    settle(&mut app);

    assert!(!is_open::<CardListRoot>(&mut app));
    assert!(is_open::<DictionariesRoot>(&mut app));
}
