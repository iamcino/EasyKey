use easykey2::settings::MemorySettingsStore;
use easykey2::{wire_settings_window, OnboardingWindow, SettingsWindow, ShellState};
use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::platform::WindowEvent;
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;

fn set_preedit(window: &slint::Window, text: &str) {
    let event = InternalKeyEvent {
        event_type: KeyEventType::UpdateComposition,
        preedit_text: text.into(),
        ..Default::default()
    };
    window.dispatch_event(WindowEvent::internal(event));
}

fn press_return(window: &slint::Window) {
    let text = slint::platform::Key::Return.into();
    window.dispatch_event(WindowEvent::KeyPressed { text });
}

#[test]
fn composition_confirming_enter_does_not_start_onboarding() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = OnboardingWindow::new().unwrap();
    ui.show().unwrap();

    let started = Rc::new(Cell::new(false));
    ui.on_start_onboarding({
        let started = started.clone();
        move || started.set(true)
    });

    set_preedit(ui.window(), "tieeng");
    assert!(ui.get_try_composition_active());
    press_return(ui.window());
    assert!(
        !started.get(),
        "Enter while preedit is active must belong to the composition"
    );

    set_preedit(ui.window(), "");
    assert!(!ui.get_try_composition_active());
    press_return(ui.window());
    assert!(
        started.get(),
        "Enter with no composition remains the onboarding keyboard default"
    );
}

fn type_text(window: &slint::Window, text: &str) {
    for ch in text.chars() {
        window.dispatch_event(WindowEvent::KeyPressed {
            text: ch.to_string().into(),
        });
    }
}

#[test]
fn composition_confirming_enter_does_not_add_a_shortcut_row() {
    i_slint_backend_testing::init_no_event_loop();
    let store = Rc::new(MemorySettingsStore::new());
    let shell = Rc::new(ShellState::load_with_words(
        store.clone(),
        easykey2::words::WordStore::in_memory(),
    ));
    let ui = SettingsWindow::new().unwrap();
    wire_settings_window(&ui, shell.clone());
    ui.show().unwrap();

    ui.set_shortcut_sheet_open(true);
    type_text(ui.window(), "ko");
    // Enter goes on to the second field.
    press_return(ui.window());
    slint::platform::update_timers_and_animations();
    assert!(shell.settings.borrow().shortcuts.is_empty());
    type_text(ui.window(), "không");

    set_preedit(ui.window(), "x");
    press_return(ui.window());
    assert!(
        shell.settings.borrow().shortcuts.is_empty(),
        "Enter while preedit is active must commit the composition, not add the row"
    );

    set_preedit(ui.window(), "");
    press_return(ui.window());
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "Enter with no composition remains the sheet's add action"
    );
    let entry = shell.settings.borrow().shortcuts[0].clone();
    assert_eq!(
        (entry.trigger.as_str(), entry.replacement.as_str()),
        ("ko", "không")
    );
    // Both fields are empty again and the first one has the focus.
    type_text(ui.window(), "vn");
    press_return(ui.window());
    slint::platform::update_timers_and_animations();
    type_text(ui.window(), "Việt Nam");
    press_return(ui.window());
    assert_eq!(shell.settings.borrow().shortcuts[1].trigger, "vn");
}
