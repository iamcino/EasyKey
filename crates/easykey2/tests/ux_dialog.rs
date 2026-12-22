use easykey2::{UpdateErrorWindow, UpdateNoticeWindow};
use i_slint_backend_testing::ElementHandle;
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

#[test]
fn update_dialogs_focus_primary_and_escape_takes_the_no_choice_route() {
    i_slint_backend_testing::init_no_event_loop();

    let notice = UpdateNoticeWindow::new().unwrap();
    notice.show().unwrap();
    assert!(
        notice.get_update_has_focus(),
        "Update is the initial keyboard default in the notice"
    );
    let notice_later = Rc::new(Cell::new(false));
    let notice_closed = Rc::new(Cell::new(false));
    notice.on_later({
        let notice_later = notice_later.clone();
        move || notice_later.set(true)
    });
    notice.on_close_window({
        let notice_closed = notice_closed.clone();
        move || notice_closed.set(true)
    });
    press_escape(notice.window());
    assert!(notice_later.get(), "notice Esc chooses Later, not Update");
    assert!(
        notice_closed.get(),
        "notice Esc closes through the no-choice route"
    );

    let notice_x = UpdateNoticeWindow::new().unwrap();
    notice_x.show().unwrap();
    let x_later = Rc::new(Cell::new(false));
    notice_x.on_later({
        let x_later = x_later.clone();
        move || x_later.set(true)
    });
    let caption_buttons =
        ElementHandle::find_by_element_type_name(&notice_x, "CaptionButton").collect::<Vec<_>>();
    let close_button = caption_buttons.last().expect("caption close button exists");
    click(close_button, notice_x.window());
    assert!(x_later.get(), "notice X chooses Later, not Update");

    let error = UpdateErrorWindow::new().unwrap();
    error.show().unwrap();
    assert!(
        error.get_retry_has_focus(),
        "Download again is the initial keyboard default in the error dialog"
    );
    let error_closed = Rc::new(Cell::new(false));
    error.on_close_window({
        let error_closed = error_closed.clone();
        move || error_closed.set(true)
    });
    press_escape(error.window());
    assert!(error_closed.get(), "error Esc closes without retrying");
}

#[test]
fn mode_arrows_follow_visible_choices_and_move_focus() {
    use slint::platform::Key;
    i_slint_backend_testing::init_no_event_loop();
    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let first = ElementHandle::find_by_element_type_name(&ui, "EasyKeyRadioRow")
        .next()
        .unwrap();
    ui.set_mode(2);
    click(&first, ui.window());
    assert_eq!(ui.get_mode(), 0);
    for (two, key, expected) in [
        (false, Key::DownArrow, 1),
        (false, Key::DownArrow, 2),
        (false, Key::DownArrow, 0),
        (false, Key::UpArrow, 2),
        (true, Key::UpArrow, 0),
        (true, Key::DownArrow, 2),
    ] {
        ui.set_only_two_modes(two);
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
fn destructive_sheets_default_to_cancel_and_tab_to_confirm() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = easykey2::SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let calls = Rc::new(Cell::new(0));
    let reset = calls.clone();
    ui.on_reset_settings(move || reset.set(reset.get() + 1));
    let remove = calls.clone();
    ui.on_remove_app(move || remove.set(remove.get() + 10));
    let key = |text: slint::SharedString| {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    for remove in [false, true] {
        let open = || {
            if remove {
                ui.set_remove_confirm_open(true);
            } else {
                ui.set_reset_confirm_open(true);
            }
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
        assert!(!ui.get_remove_confirm_open() && !ui.get_reset_confirm_open());
        open();
        key(slint::platform::Key::Tab.into());
        key(slint::platform::Key::Return.into());
        assert_eq!(calls.get(), before + if remove { 10 } else { 1 });
    }
}
