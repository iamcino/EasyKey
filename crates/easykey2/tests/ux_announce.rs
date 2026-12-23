use easykey2::SettingsWindow;
use i_slint_backend_testing::{AccessibleLiveness, ElementHandle};
use slint::ComponentHandle;

#[test]
fn the_typing_in_row_is_a_polite_live_status_region() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();
    ui.set_page(2);
    ui.set_active_app_name("Google Chrome".into());
    ui.set_input_path("TSF".into());
    let typing_in = ElementHandle::find_by_accessible_label(&ui, "Google Chrome · TSF")
        .next()
        .expect("Typing in row is exposed as a status region");
    assert_eq!(
        typing_in.accessible_live_region(),
        Some(AccessibleLiveness::Polite)
    );

    ui.set_active_app_name("Notepad".into());
    ui.set_input_path("hook fallback".into());
    ui.set_input_path_reason(
        "TSF refused input in this app; EasyKey uses the hook fallback".into(),
    );
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Notepad · hook fallback")
            .next()
            .is_some(),
        "the live typing-path label tracks app and path changes"
    );
}
