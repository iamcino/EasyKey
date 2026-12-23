use easykey2::SettingsWindow;
use i_slint_backend_testing::{AccessibleLiveness, ElementHandle};
use slint::ComponentHandle;

#[test]
fn status_card_and_typing_in_row_are_polite_live_status_regions() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();
    // On the first page the tiles say it.
    ui.set_page(1);

    let status = ElementHandle::find_by_accessible_label(&ui, "Tiếng Việt · Telex · Unicode")
        .next()
        .expect("status card is exposed by its mode and method");
    assert_eq!(
        status.accessible_live_region(),
        Some(AccessibleLiveness::Polite)
    );

    ui.set_status_mode("Anh-Việt".into());
    ui.set_status_method("VNI · Unicode".into());
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Anh-Việt · VNI · Unicode")
            .next()
            .is_some(),
        "the live status label tracks mode and method changes"
    );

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
