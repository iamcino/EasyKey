use easykey2::HotkeyCaptureWindow;
use i_slint_backend_testing::ElementHandle;
use i_slint_core::input::{InternalKeyEvent, KeyEvent, KeyEventType, KeyboardModifiers};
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
    window.dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Return.into(),
    });
}

fn press_alt_z(window: &slint::Window) {
    let mut alt_event = KeyEvent::default();
    alt_event.text = slint::platform::Key::Alt.into();
    window.dispatch_event(WindowEvent::internal(InternalKeyEvent {
        key_event: alt_event,
        event_type: KeyEventType::KeyPressed,
        ..Default::default()
    }));

    let mut modifiers = KeyboardModifiers::default();
    modifiers.alt = true;
    let mut key_event = KeyEvent::default();
    key_event.text = "z".into();
    key_event.modifiers = modifiers;
    let event = InternalKeyEvent {
        key_event,
        event_type: KeyEventType::KeyPressed,
        ..Default::default()
    };
    window.dispatch_event(WindowEvent::internal(event));
}

#[test]
fn pressing_alt_z_captures_a_chord_instead_of_editing_text() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = HotkeyCaptureWindow::new().unwrap();
    ui.show().unwrap();
    ui.set_hotkey_text("Alt+Z".into());

    press_alt_z(ui.window());
    assert_eq!(ui.get_hotkey_text().as_str(), "Alt+z");
}

#[test]
fn composition_confirming_enter_does_not_capture_a_hotkey() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = HotkeyCaptureWindow::new().unwrap();
    ui.show().unwrap();

    let saved = Rc::new(Cell::new(false));
    ui.on_save_hotkey({
        let saved = saved.clone();
        move |_| saved.set(true)
    });

    set_preedit(ui.window(), "Alt");
    assert!(ui.get_composition_active());
    press_return(ui.window());
    assert!(
        !saved.get(),
        "Enter while preedit is active must not finish hotkey capture"
    );

    set_preedit(ui.window(), "");
    press_return(ui.window());
    assert!(
        saved.get(),
        "Enter with no composition remains the capture dialog keyboard default"
    );
}

#[test]
fn hotkey_conflict_slot_names_the_owning_app_without_closing_capture() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = HotkeyCaptureWindow::new().unwrap();
    ui.show().unwrap();
    let conflict = "Alt+Z đang được giữ bởi Microsoft PowerToys. Chọn tổ hợp khác hoặc đổi phím trong PowerToys.";
    ui.set_conflict_text(conflict.into());

    assert!(
        ElementHandle::find_by_accessible_label(&ui, conflict)
            .next()
            .is_some(),
        "the capture surface exposes which app owns the conflicting key"
    );
    assert!(
        ui.window().is_visible(),
        "the conflict is a recoverable inline state, not a dialog dismissal"
    );
}

#[test]
fn modifiers_alone_are_captured() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = HotkeyCaptureWindow::new().unwrap();
    ui.show().unwrap();
    for (key, shown) in [
        (slint::platform::Key::Control, "Alt+Z"),
        (slint::platform::Key::Alt, "Ctrl+Alt"),
        (slint::platform::Key::Shift, "Ctrl+Alt+Shift"),
    ] {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        assert_eq!(ui.get_hotkey_text().as_str(), shown);
    }
    // Let go, a key alone is no switch key.
    for key in [
        slint::platform::Key::Control,
        slint::platform::Key::Alt,
        slint::platform::Key::Shift,
    ] {
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "k".into() });
    assert_eq!(ui.get_hotkey_text().as_str(), "Ctrl+Alt+Shift");
}
