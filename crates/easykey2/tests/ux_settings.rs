use easykey2::settings::{MemorySettingsStore, SettingsStore, ShortcutEntry};
use easykey2::{wire_settings_window, SettingsWindow, ShellState};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;

fn click_at(element: &ElementHandle, window: &slint::Window, x_fraction: f32, y_fraction: f32) {
    let pos = element.absolute_position();
    let size = element.size();
    let point = slint::LogicalPosition::new(
        pos.x + size.width * x_fraction,
        pos.y + size.height * y_fraction,
    );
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

fn press_key(window: &slint::Window, key: slint::platform::Key) {
    window.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
}

fn shell_with_memory_store() -> (
    SettingsWindow,
    Rc<ShellState<MemorySettingsStore>>,
    Rc<MemorySettingsStore>,
) {
    i_slint_backend_testing::init_no_event_loop();
    let store = Rc::new(MemorySettingsStore::new());
    let shell = Rc::new(ShellState::load(store.clone()));
    let ui = SettingsWindow::new().unwrap();
    wire_settings_window(&ui, shell.clone());
    (ui, shell, store)
}

#[test]
fn reset_restores_defaults_but_keeps_the_shortcut_list() {
    let (ui, shell, store) = shell_with_memory_store();
    {
        let mut settings = shell.settings.borrow_mut();
        settings.smart_typing = false;
        settings.shortcuts.push(ShortcutEntry {
            trigger: "ko".into(),
            replacement: "không".into(),
        });
    }

    ui.invoke_reset_settings();

    let settings = shell.settings.borrow();
    assert!(settings.smart_typing, "reset restores the spec default");
    assert_eq!(settings.shortcuts.len(), 1, "reset keeps shortcut entries");
    assert_eq!(settings.shortcuts[0].trigger, "ko");
    drop(settings);
    assert_eq!(store.load().unwrap().settings.shortcuts.len(), 1);
}

#[test]
fn shortcut_and_game_sheets_validate_add_and_remove_through_settings() {
    let (ui, shell, store) = shell_with_memory_store();

    ui.invoke_shortcut_add("ko › không".into());
    assert_eq!(shell.settings.borrow().shortcuts.len(), 1);
    assert_eq!(store.load().unwrap().settings.shortcuts.len(), 1);

    ui.invoke_shortcut_add("ko › duplicate".into());
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "duplicate triggers are rejected"
    );
    assert!(!ui.get_shortcut_error().is_empty());

    ui.invoke_shortcut_add("Bad › x".into());
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "uppercase triggers are rejected because matching is lowercase whole-word"
    );

    ui.invoke_shortcut_remove("ko › không".into());
    assert!(shell.settings.borrow().shortcuts.is_empty());
    assert!(store.load().unwrap().settings.shortcuts.is_empty());

    ui.invoke_game_add("game.exe".into());
    assert_eq!(shell.settings.borrow().game_mode_apps, ["game.exe"]);
    ui.invoke_game_add("GAME.EXE".into());
    assert_eq!(
        shell.settings.borrow().game_mode_apps.len(),
        1,
        "game exe matching is case-insensitive on Windows"
    );
    ui.invoke_game_remove("game.exe".into());
    assert!(shell.settings.borrow().game_mode_apps.is_empty());
}

#[test]
fn switch_rows_are_full_row_accessible_controls_and_write_settings() {
    let (ui, shell, store) = shell_with_memory_store();
    ui.show().unwrap();

    let row = ElementHandle::find_by_accessible_label(&ui, "Gõ thông minh")
        .next()
        .expect("smart typing row exposes its setting name");
    assert_eq!(row.accessible_role(), Some(AccessibleRole::Switch));
    assert_eq!(row.accessible_checkable(), Some(true));
    assert_eq!(row.accessible_checked(), Some(true));
    assert!(
        row.size().height >= 48.0,
        "the row target keeps the 48 px settings-row height"
    );

    click_at(&row, ui.window(), 0.04, 0.5);
    assert!(
        !shell.settings.borrow().smart_typing,
        "clicking the row's leading label area toggles the switch, not just the small switch art"
    );
    assert!(!store.load().unwrap().settings.smart_typing);
    assert_eq!(row.accessible_checked(), Some(false));

    row.invoke_accessible_default_action();
    assert!(
        shell.settings.borrow().smart_typing,
        "the accessible default action toggles the same setting"
    );
    assert!(store.load().unwrap().settings.smart_typing);
}

#[test]
fn reset_requires_confirmation_and_escape_takes_the_no_choice_route() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.show().unwrap();
    {
        let mut settings = shell.settings.borrow_mut();
        settings.smart_typing = false;
        settings.shortcuts.push(ShortcutEntry {
            trigger: "ko".into(),
            replacement: "không".into(),
        });
    }
    ui.set_page(4);

    let reset_buttons = ElementHandle::find_by_accessible_label(&ui, "Đặt lại")
        .filter(|element| element.type_name().as_deref() == Some("PillButton"))
        .collect::<Vec<_>>();
    assert_eq!(
        reset_buttons.len(),
        1,
        "only the row action exists before confirmation"
    );
    click_at(&reset_buttons[0], ui.window(), 0.5, 0.5);
    assert!(ui.get_reset_confirm_open());
    assert!(
        !shell.settings.borrow().smart_typing,
        "opening the confirmation does not reset anything"
    );
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Đặt lại mọi cài đặt?")
            .next()
            .is_some(),
        "the reset confirmation is exposed by its question"
    );

    press_key(ui.window(), slint::platform::Key::Escape);
    assert!(!ui.get_reset_confirm_open(), "Esc closes without a choice");
    assert!(!shell.settings.borrow().smart_typing);

    let reset_buttons = ElementHandle::find_by_accessible_label(&ui, "Đặt lại")
        .filter(|element| element.type_name().as_deref() == Some("PillButton"))
        .collect::<Vec<_>>();
    click_at(&reset_buttons[0], ui.window(), 0.5, 0.5);
    assert!(ui.get_reset_confirm_open());
    press_key(ui.window(), slint::platform::Key::Tab);
    press_key(ui.window(), slint::platform::Key::Tab);
    press_key(ui.window(), slint::platform::Key::Return);
    assert!(
        !ui.get_reset_confirm_open() && !shell.settings.borrow().smart_typing,
        "two Tabs cycle back to Cancel inside the dialog instead of escaping into the page"
    );

    click_at(&reset_buttons[0], ui.window(), 0.5, 0.5);
    assert!(ui.get_reset_confirm_open());
    press_key(ui.window(), slint::platform::Key::Tab);
    press_key(ui.window(), slint::platform::Key::Return);

    assert!(!ui.get_reset_confirm_open());
    assert!(
        shell.settings.borrow().smart_typing,
        "confirming through the keyboard resets settings"
    );
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "the confirmed reset keeps the shortcut list"
    );
}

#[test]
fn remove_requires_confirmation_before_emitting_remove_intent() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let removed = Rc::new(Cell::new(false));
    ui.on_remove_app({
        let removed = removed.clone();
        move || removed.set(true)
    });
    ui.set_page(4);

    let remove_buttons = ElementHandle::find_by_accessible_label(&ui, "Gỡ")
        .filter(|element| element.type_name().as_deref() == Some("PillButton"))
        .collect::<Vec<_>>();
    assert_eq!(remove_buttons.len(), 1);
    click_at(&remove_buttons[0], ui.window(), 0.5, 0.5);
    assert!(ui.get_remove_confirm_open());
    assert!(
        !removed.get(),
        "opening the confirmation emits no remove intent"
    );
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Gỡ EasyKey khỏi Windows?")
            .next()
            .is_some(),
        "the remove confirmation is exposed by its question"
    );

    press_key(ui.window(), slint::platform::Key::Escape);
    assert!(!ui.get_remove_confirm_open());
    assert!(!removed.get(), "Esc keeps the no-choice route");

    click_at(&remove_buttons[0], ui.window(), 0.5, 0.5);
    press_key(ui.window(), slint::platform::Key::Tab);
    press_key(ui.window(), slint::platform::Key::Return);
    assert!(!ui.get_remove_confirm_open());
    assert!(
        removed.get(),
        "only the confirmed choice emits remove intent"
    );
}

#[test]
fn mode_rows_are_named_radio_controls_and_write_the_mode_setting() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.show().unwrap();

    let mixed = ElementHandle::find_by_accessible_label(&ui, "Anh-Việt")
        .find(|element| element.type_name().as_deref() == Some("EasyKeyRadioRow"))
        .expect("the Mixed mode row exposes its mode name");
    assert_eq!(mixed.accessible_role(), Some(AccessibleRole::RadioButton));
    assert_eq!(mixed.accessible_checkable(), Some(true));
    assert_eq!(mixed.accessible_checked(), Some(false));
    assert_eq!(
        mixed.size().height,
        46.0,
        "mode rows keep the 46 px geometry"
    );

    click_at(&mixed, ui.window(), 0.08, 0.5);
    assert!(matches!(
        shell.settings.borrow().mode,
        easykey2::settings::Mode::Mixed
    ));
    assert_eq!(mixed.accessible_checked(), Some(true));

    let english = ElementHandle::find_by_accessible_label(&ui, "Tiếng Anh")
        .find(|element| element.type_name().as_deref() == Some("EasyKeyRadioRow"))
        .expect("the English mode row exposes its mode name");
    english.invoke_accessible_default_action();
    assert!(matches!(
        shell.settings.borrow().mode,
        easykey2::settings::Mode::English
    ));
}

#[test]
fn accent_presets_are_named_radio_controls_with_mouse_and_accessible_activation() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.show().unwrap();
    ui.set_page(3);

    let cham = ElementHandle::find_by_accessible_label(&ui, "Chàm")
        .find(|element| element.type_name().as_deref() == Some("AccentChoice"))
        .expect("the preset swatch exposes its Vietnamese color name");
    assert_eq!(cham.accessible_role(), Some(AccessibleRole::RadioButton));
    assert_eq!(cham.accessible_checkable(), Some(true));
    assert_eq!(cham.accessible_checked(), Some(false));

    click_at(&cham, ui.window(), 0.5, 0.5);
    assert_eq!(
        ui.get_accent_preset(),
        1,
        "clicking the swatch art picks Chàm"
    );
    assert_eq!(cham.accessible_checked(), Some(true));

    let mocha = ElementHandle::find_by_accessible_label(&ui, "Mocha")
        .find(|element| element.type_name().as_deref() == Some("AccentChoice"))
        .expect("the Mocha swatch exposes its preset name");
    mocha.invoke_accessible_default_action();
    assert_eq!(ui.get_accent_preset(), 7);
    assert!(matches!(
        shell.settings.borrow().accent_preset,
        easykey2::settings::AccentPreset::Mocha
    ));
}

#[test]
fn custom_accent_errors_preserve_typed_text_and_auto_dark_is_contrast_checked() {
    let (ui, shell, store) = shell_with_memory_store();

    ui.set_accent_light("red".into());
    ui.invoke_string_setting_changed("accent_light".into(), "red".into());
    assert_eq!(
        ui.get_accent_light(),
        "red",
        "the malformed typed text stays in the field"
    );
    assert!(!ui.get_accent_error().is_empty());
    assert_eq!(shell.settings.borrow().accent_light, "#005FB8");
    assert_eq!(store.load().unwrap().settings.accent_light, "#005FB8");

    ui.set_accent_light("#FFFF00".into());
    ui.invoke_string_setting_changed("accent_light".into(), "#FFFF00".into());
    assert_eq!(
        ui.get_accent_light(),
        "#FFFF00",
        "a contrast failure also preserves the typed text"
    );
    assert!(!ui.get_accent_error().is_empty());
    assert_eq!(shell.settings.borrow().accent_light, "#005FB8");

    ui.set_accent_light("#005fb8".into());
    ui.invoke_string_setting_changed("accent_light".into(), "#005fb8".into());
    assert!(ui.get_accent_error().is_empty());
    assert_eq!(shell.settings.borrow().accent_light, "#005FB8");
    assert_eq!(
        shell.settings.borrow().accent_dark,
        "#2677C3",
        "auto dark derives the nearest step that passes both white-text and dark-card contrast"
    );
    assert_eq!(store.load().unwrap().settings.accent_dark, "#2677C3");
}
