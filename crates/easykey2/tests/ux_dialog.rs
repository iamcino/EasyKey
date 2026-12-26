use easykey2::{NewVersion, TrayWindow};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;

fn press_escape(window: &slint::Window) {
    window.dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
}

fn click(element: &ElementHandle, window: &slint::Window) {
    let pos = element.absolute_position();
    let size = element.size();
    let point = slint::LogicalPosition::new(pos.x + size.width / 2.0, pos.y + size.height / 2.0);
    window.dispatch_event(WindowEvent::PointerMoved { position: point });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: point,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: point,
        button: PointerEventButton::Left,
    });
}

/// Lets what follows a changed property happen.
fn settle() {
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(500));
}

fn named(ui: &impl ComponentHandle, label: &str, role: AccessibleRole) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(ui, label)
        .find(|element| element.accessible_role() == Some(role))
}

#[test]
fn a_new_version_is_offered_in_the_panel_and_on_the_system_page() {
    i_slint_backend_testing::init_no_event_loop();
    let button = |ui: &TrayWindow, label: &str| named(ui, label, AccessibleRole::Button);
    let panel = TrayWindow::new().unwrap();
    panel.show().unwrap();
    assert!(button(&panel, "Cập nhật").is_none());

    let news = NewVersion {
        version: "2.0.1".into(),
        size: "8,4 MB".into(),
        ..Default::default()
    };
    panel.set_new_version(news.clone());
    let clicks = Rc::new(Cell::new((0, 0)));
    panel.on_update_now({
        let clicks = clicks.clone();
        move || clicks.set((clicks.get().0 + 1, clicks.get().1))
    });
    panel.on_update_later({
        let clicks = clicks.clone();
        move || clicks.set((clicks.get().0, clicks.get().1 + 1))
    });
    button(&panel, "Cập nhật")
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(clicks.get(), (1, 0));
    button(&panel, "Để sau")
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(clicks.get(), (1, 1));

    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    // The first page has the button as well.
    ui.set_page(0);
    assert!(named(&ui, "Cập nhật", AccessibleRole::Button).is_none());
    ui.set_new_version(news.clone());
    let updates = Rc::new(Cell::new(0));
    ui.on_update_now({
        let updates = updates.clone();
        move || updates.set(updates.get() + 1)
    });
    named(&ui, "Cập nhật", AccessibleRole::Button)
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(updates.get(), 1);
    ui.set_page(4);
    ui.set_new_version(NewVersion {
        problem: "Chữ ký không khớp.".into(),
        ..news
    });
    assert!(
        named(&ui, "Cập nhật", AccessibleRole::Button).is_none(),
        "a file that is not genuine cannot be installed"
    );
    let opened = Rc::new(Cell::new(false));
    ui.on_open_download({
        let opened = opened.clone();
        move || opened.set(true)
    });
    named(&ui, "Mở trang tải", AccessibleRole::Button)
        .unwrap()
        .invoke_accessible_default_action();
    assert!(opened.get());
    named(&ui, "Thử lại", AccessibleRole::Button)
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(updates.get(), 2);
    let closed = Rc::new(Cell::new(false));
    ui.on_update_later({
        let closed = closed.clone();
        move || closed.set(true)
    });
    named(&ui, "Để sau", AccessibleRole::Button)
        .unwrap()
        .invoke_accessible_default_action();
    assert!(closed.get());
}

#[test]
fn the_panel_tells_how_a_search_from_the_menu_went() {
    i_slint_backend_testing::init_no_event_loop();
    let panel = TrayWindow::new().unwrap();
    panel.show().unwrap();
    let height = panel.get_wanted_height();
    let says = |text: &str| {
        ElementHandle::find_by_accessible_label(&panel, text)
            .next()
            .is_some()
    };
    panel.set_app_version("2.1.0".into());
    panel.set_update_status("Đang kiểm tra…".into());
    assert_eq!(panel.get_wanted_height(), height, "nobody asked");
    panel.set_looking(true);
    settle();
    assert!(panel.get_wanted_height() > height);
    assert!(says("Phiên bản 2.1.0"));
    panel.set_new_version(NewVersion {
        version: "2.1.1".into(),
        ..Default::default()
    });
    assert!(!says("Phiên bản 2.1.0"), "the new one is there instead");
    assert!(named(&panel, "Cập nhật", AccessibleRole::Button).is_some());
}

#[test]
fn the_panel_knows_the_modes_that_are_shown_and_closes_with_escape() {
    i_slint_backend_testing::init_no_event_loop();
    let panel = TrayWindow::new().unwrap();
    panel.show().unwrap();
    let chosen = Rc::new(Cell::new(-1));
    panel.on_mode_chosen({
        let chosen = chosen.clone();
        move |mode| chosen.set(mode)
    });
    let radio = |label: &str| named(&panel, label, AccessibleRole::RadioButton);
    radio("Anh-Việt")
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(chosen.get(), 1);
    panel.set_only_two_modes(true);
    panel.set_mode(0);
    settle();
    assert!(radio("Anh-Việt").is_none());
    radio("Tiếng Anh")
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(chosen.get(), 2);

    let dismissed = Rc::new(Cell::new(false));
    panel.on_dismissed({
        let dismissed = dismissed.clone();
        move || dismissed.set(true)
    });
    press_escape(panel.window());
    assert!(dismissed.get());
}

#[test]
fn mode_arrows_follow_visible_choices_and_move_focus() {
    use slint::platform::Key;
    i_slint_backend_testing::init_no_event_loop();
    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let first = named(&ui, "Tiếng Việt", AccessibleRole::RadioButton).unwrap();
    ui.set_mode(2);
    click(&first, ui.window());
    assert_eq!(ui.get_mode(), 0);
    for (two, key, expected) in [
        (false, Key::DownArrow, 1),
        (false, Key::DownArrow, 2),
        (false, Key::DownArrow, 2),
        (false, Key::UpArrow, 1),
        (true, Key::DownArrow, 2),
        (true, Key::UpArrow, 0),
    ] {
        ui.set_only_two_modes(two);
        settle();
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        assert_eq!(ui.get_mode(), expected);
    }
}

#[test]
fn escape_closes_both_list_sheets() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    ui.set_shortcut_sheet_open(true);
    assert!(
        ElementHandle::find_by_element_type_name(&ui, "EasyKeyListSheet")
            .next()
            .is_some()
    );
    press_escape(ui.window());
    assert!(!ui.get_shortcut_sheet_open());
    ui.set_game_sheet_open(true);
    assert!(
        ElementHandle::find_by_element_type_name(&ui, "EasyKeyListSheet")
            .next()
            .is_some()
    );
    press_escape(ui.window());
    assert!(!ui.get_game_sheet_open());
}

#[test]
fn the_reset_sheet_defaults_to_cancel_and_tab_to_confirm() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let calls = Rc::new(Cell::new(0));
    let reset = calls.clone();
    ui.on_reset_settings(move || reset.set(reset.get() + 1));
    let key = |text: slint::SharedString| {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    let open = || {
        ui.set_reset_confirm_open(true);
        assert!(
            ElementHandle::find_by_element_type_name(&ui, "EasyKeyConfirmSheet")
                .next()
                .is_some()
        );
    };
    let before = calls.get();
    open();
    key(slint::platform::Key::Return.into());
    assert_eq!(calls.get(), before);
    assert!(!ui.get_reset_confirm_open());
    open();
    key(slint::platform::Key::Tab.into());
    key(slint::platform::Key::Return.into());
    assert_eq!(calls.get(), before + 1);
}
