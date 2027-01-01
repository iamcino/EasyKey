use easykey2::settings::{MemorySettingsStore, Mode, SettingsStore, ShortcutEntry};
use easykey2::{wire_settings_window, SettingsWindow, ShellState};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::ComponentHandle;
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

fn scroll_to_the_end(window: &slint::Window) {
    window.dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(220.0, 200.0),
        delta_x: 0.0,
        delta_y: -2000.0,
    });
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(1));
}

fn word() -> easykey2::apps::FrontApp {
    easykey2::apps::FrontApp {
        path: r"C:\Office\winword.exe".into(),
        title: "Word".into(),
        pid: 1,
        out_of_reach: false,
    }
}

fn shell_with_memory_store() -> (
    SettingsWindow,
    Rc<ShellState<MemorySettingsStore>>,
    Rc<MemorySettingsStore>,
) {
    i_slint_backend_testing::init_no_event_loop();
    let store = Rc::new(MemorySettingsStore::new());
    let shell = Rc::new(ShellState::load_detached(
        store.clone(),
        easykey2::words::WordStore::in_memory(),
    ));
    // The tests read Vietnamese texts, whatever the language of Windows is.
    shell.settings.borrow_mut().ui_language = easykey2::settings::UiLanguage::Vietnamese;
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

    ui.invoke_shortcut_add("ko".into(), "không".into());
    assert_eq!(shell.settings.borrow().shortcuts.len(), 1);
    assert_eq!(store.load().unwrap().settings.shortcuts.len(), 1);

    ui.invoke_shortcut_add("Ko".into(), "duplicate".into());
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "duplicate triggers are rejected"
    );
    assert!(!ui.get_shortcut_error().is_empty());

    ui.invoke_shortcut_add("two words".into(), "x".into());
    assert_eq!(
        shell.settings.borrow().shortcuts.len(),
        1,
        "a trigger is one word"
    );

    ui.invoke_shortcut_remove("ko › không".into());
    assert!(shell.settings.borrow().shortcuts.is_empty());
    assert!(store.load().unwrap().settings.shortcuts.is_empty());

    shell.settings.borrow_mut().game_mode_apps.clear();
    ui.invoke_app_add("game.exe".into(), false);
    assert_eq!(shell.settings.borrow().game_mode_apps, ["game.exe"]);
    ui.invoke_app_add("GAME.EXE".into(), false);
    assert_eq!(
        shell.settings.borrow().game_mode_apps.len(),
        1,
        "game exe matching is case-insensitive on Windows"
    );
    ui.invoke_app_add("Game.exe".into(), true);
    assert!(!ui.get_app_error().is_empty(), "never on both lists");
    ui.invoke_app_remove("game.exe".into(), false);
    assert!(shell.settings.borrow().game_mode_apps.is_empty());
}

#[test]
fn switch_rows_are_full_row_accessible_controls_and_write_settings() {
    let (ui, shell, store) = shell_with_memory_store();
    ui.show().unwrap();
    ui.set_page(5);

    let row = ElementHandle::find_by_accessible_label(&ui, "Gõ thông minh")
        .find(|element| element.type_name().as_deref() == Some("MaterialSwitch"))
        .expect("smart typing row exposes its setting name");
    assert_eq!(row.accessible_role(), Some(AccessibleRole::Switch));
    assert_eq!(row.accessible_checkable(), Some(true));
    assert_eq!(row.accessible_checked(), Some(true));
    let whole = ElementHandle::find_by_element_type_name(&ui, "EasyKeyToggleRow")
        .next()
        .unwrap();
    assert!(whole.size().height >= 46.0, "{}", whole.size().height);

    click_at(&whole, ui.window(), 0.04, 0.5);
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
    scroll_to_the_end(ui.window());

    let reset_buttons = ElementHandle::find_by_accessible_label(&ui, "Đặt lại")
        .filter(|element| element.type_name().as_deref() == Some("MaterialButton"))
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
        .filter(|element| element.type_name().as_deref() == Some("MaterialButton"))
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
fn modes_are_named_radio_controls_and_write_the_mode_setting() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.show().unwrap();

    let mixed = ElementHandle::find_by_accessible_label(&ui, "Anh-Việt")
        .find(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
        .expect("the Mixed mode exposes its mode name");
    assert_eq!(mixed.accessible_role(), Some(AccessibleRole::RadioButton));
    assert_eq!(mixed.accessible_checkable(), Some(true));
    assert_eq!(mixed.accessible_checked(), Some(false));

    click_at(&mixed, ui.window(), 0.08, 0.5);
    assert!(matches!(
        shell.settings.borrow().mode,
        easykey2::settings::Mode::Mixed
    ));
    assert_eq!(mixed.accessible_checked(), Some(true));

    let english = ElementHandle::find_by_accessible_label(&ui, "Tiếng Anh")
        .find(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
        .expect("the English mode exposes its mode name");
    english.invoke_accessible_default_action();
    assert!(matches!(
        shell.settings.borrow().mode,
        easykey2::settings::Mode::English
    ));
}

#[test]
fn the_material_is_a_named_choice_and_is_saved() {
    use easykey2::settings::MaterialKind;
    let (ui, shell, store) = shell_with_memory_store();
    easykey2::apply_settings_to_window(&ui, &shell.settings.borrow());
    ui.show().unwrap();
    ui.set_page(3);
    let choice = |label: &str| {
        ElementHandle::find_by_accessible_label(&ui, label)
            .find(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
            .unwrap()
    };
    assert_eq!(choice("Sứ").accessible_checked(), Some(true));
    choice("Mực").invoke_accessible_default_action();
    assert_eq!(store.load().unwrap().settings.material, MaterialKind::Ink);
    assert_eq!(choice("Mực").accessible_checked(), Some(true));
    assert_eq!(ui.global::<easykey2::Material>().get_kind(), 3);
}

#[test]
fn own_words_are_added_checked_and_removed_through_settings() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.invoke_word_add(" IPhone ".into(), 0);
    ui.invoke_word_add("đắk".into(), 1);
    assert_eq!(shell.words.borrow().entries().len(), 2);
    assert_eq!(ui.get_word_highlight(), "đắk");
    ui.invoke_word_add("iphone".into(), 1);
    assert!(!ui.get_word_error().is_empty(), "a second entry is refused");
    // The first word turns the list on: it is there to be used.
    assert!(ui.get_private_words());
    assert_eq!(shell.words_snapshot().entries().len(), 2);
    ui.invoke_word_remove("iphone".into());
    assert_eq!(shell.words_snapshot().entries().len(), 1);
    // Who turned it off keeps it off.
    ui.invoke_bool_setting_changed("private_words".into(), false);
    ui.invoke_word_add("mask".into(), 0);
    assert!(shell.words_snapshot().is_empty());
}

#[test]
fn a_file_with_words_is_offered_and_put_in_the_list() {
    let (ui, shell, _store) = shell_with_memory_store();
    easykey2::offer_word_file(&ui, &shell, b"");
    assert!(ui.get_word_file_status().contains("không có từ nào"));
    // Nothing to lose: no question.
    easykey2::offer_word_file(&ui, &shell, "mask\nđắk\nhai từ\n".as_bytes());
    assert!(ui.get_word_file_question().is_empty());
    assert_eq!(
        ui.get_word_file_status(),
        "Đã nạp 2 từ, 1 dòng không đọc được"
    );
    assert!(ui.get_private_words());
    assert_eq!(shell.words_snapshot().entries().len(), 2);

    let (saved, count) = easykey2::words_to_save(&shell);
    assert_eq!(count, 2);
    ui.invoke_word_add("iphone".into(), 0);
    easykey2::offer_word_file(&ui, &shell, saved.as_bytes());
    let question = ui.get_word_file_question();
    assert!(
        question.contains("File có 2 từ, danh sách đang có 3 từ."),
        "{question}"
    );
    ui.invoke_word_file_answered(false);
    assert_eq!(ui.get_word_file_status(), "Đã nạp 0 từ, 2 từ đã có sẵn");
    easykey2::offer_word_file(&ui, &shell, saved.as_bytes());
    ui.invoke_word_file_answered(true);
    assert_eq!(shell.words.borrow().entries().len(), 2);
}

#[test]
fn words_taken_back_are_remembered_only_when_allowed() {
    let (ui, shell, _store) = shell_with_memory_store();
    ui.invoke_word_restored("its".into());
    assert!(shell.words.borrow().learned().is_empty());
    ui.invoke_bool_setting_changed("learn_corrections".into(), true);
    ui.invoke_word_restored("its".into());
    ui.invoke_word_restored("its".into());
    assert_eq!(shell.words.borrow().learned(), [("its".to_string(), 2)]);
    assert_eq!(shell.words_snapshot().entries().len(), 1);
    ui.invoke_bool_setting_changed("learn_corrections".into(), false);
    assert!(shell.words_snapshot().is_empty());
    ui.invoke_learned_remove("its".into());
    assert!(shell.words.borrow().learned().is_empty());
}

#[test]
fn an_app_out_of_reach_says_why() {
    let (ui, shell, _store) = shell_with_memory_store();
    shell.app_in_front(easykey2::apps::FrontApp {
        path: r"C:\Windows\notepad.exe".into(),
        title: "Notepad".into(),
        pid: 1,
        out_of_reach: true,
    });
    easykey2::apply_front_to_window(&ui, &shell);
    assert_eq!(ui.get_input_path(), "Bị chặn");
    assert!(ui.get_input_path_reason().contains("quyền Admin"));
}

#[test]
fn a_shortcut_is_changed_in_its_place() {
    let (ui, shell, store) = shell_with_memory_store();
    ui.invoke_shortcut_add("ko".into(), "không".into());
    ui.invoke_shortcut_add("dc".into(), "được".into());

    ui.invoke_shortcut_edit("ko › không".into(), "hok".into(), "không".into());
    ui.invoke_shortcut_edit("hok › không".into(), "dc".into(), "không".into());
    assert!(
        !ui.get_shortcut_error().is_empty(),
        "a short form that another row has is refused"
    );
    let saved = store.load().unwrap().settings.shortcuts;
    let saved: Vec<_> = saved.iter().map(|s| s.trigger.as_str()).collect();
    assert_eq!(saved, ["hok", "dc"]);
    assert_eq!(shell.settings.borrow().shortcuts.len(), 2);
}

#[test]
fn the_encoding_is_chosen_for_every_app_or_for_the_one_in_front() {
    use easykey2::settings::Encoding;
    let (ui, shell, _store) = shell_with_memory_store();
    shell.app_in_front(word());
    ui.show().unwrap();

    ui.set_page(2);
    easykey2::apply_front_to_window(&ui, &shell);
    ui.invoke_int_setting_changed("encoding_here".into(), 1);
    assert_eq!(shell.settings.borrow().encoding, Encoding::Tcvn3);
    assert_eq!(shell.settings.borrow().default_encoding, Encoding::Unicode);

    ui.set_page(0);
    ElementHandle::find_by_accessible_label(&ui, "Bảng mã")
        .next()
        .expect("the encoding is on the first page")
        .invoke_accessible_default_action();
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(1));
    let option = ElementHandle::find_by_accessible_label(&ui, "VNI Windows")
        .find(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
        .expect("the row opens to its choices");
    option.invoke_accessible_default_action();
    assert_eq!(shell.settings.borrow().encoding, Encoding::VniWindows);
    assert_eq!(
        shell.settings.borrow().default_encoding,
        Encoding::VniWindows
    );
}

#[test]
fn the_app_in_front_is_typed_in_or_a_game_or_off() {
    use easykey2::apps::Reach;
    let (ui, shell, store) = shell_with_memory_store();
    ui.show().unwrap();
    ui.set_page(2);
    let row =
        |ui: &SettingsWindow| ElementHandle::find_by_accessible_label(ui, "Dùng ở đây").next();
    assert!(row(&ui).is_none(), "no app was in front yet");

    shell.app_in_front(word());
    easykey2::apply_front_to_window(&ui, &shell);
    assert!(row(&ui).is_some(), "the row is there once an app is known");
    let games = shell.settings.borrow().game_mode_apps.len();

    ui.invoke_use_here(1);
    assert_eq!(
        store.load().unwrap().settings.game_mode_apps[games..],
        ["winword.exe"]
    );
    assert_eq!(ui.get_app_use(), 1);
    assert_eq!(shell.reach(), Reach::Game);
    assert_eq!(shell.engine_settings().mode, Mode::English);

    // Enter opens the chat; so do the switch keys, in the mode in use.
    shell.chat(true);
    assert_eq!(shell.engine_settings().mode, Mode::Vietnamese);
    shell.chat(false);
    shell.switch_keys();
    assert_eq!(shell.reach(), Reach::Chat);
    assert_eq!(shell.engine_settings().mode, Mode::Vietnamese);
    shell.switch_keys();
    assert_eq!(shell.engine_settings().mode, Mode::Mixed);

    ui.invoke_use_here(2);
    assert_eq!(store.load().unwrap().settings.game_mode_apps.len(), games);
    assert_eq!(ui.get_app_use(), 2);
    assert_eq!(shell.reach(), Reach::Nothing);
    assert_eq!(shell.engine_settings().mode, Mode::English);

    ui.invoke_use_here(0);
    assert_eq!(shell.reach(), Reach::Everything);
    assert_eq!(shell.engine_settings().mode, Mode::Mixed);
}
#[test]
fn escape_goes_back_page_by_page_and_then_closes() {
    let (ui, _shell, _store) = shell_with_memory_store();
    let closed = Rc::new(std::cell::Cell::new(false));
    ui.on_close_window({
        let closed = closed.clone();
        move || closed.set(true)
    });
    ui.show().unwrap();
    ui.set_page(5);
    for page in [9, 0] {
        press_key(ui.window(), slint::platform::Key::Tab);
        press_key(ui.window(), slint::platform::Key::Escape);
        assert_eq!(ui.get_page(), page);
        assert!(!closed.get());
    }
    press_key(ui.window(), slint::platform::Key::Tab);
    press_key(ui.window(), slint::platform::Key::Escape);
    assert!(closed.get());
}

#[test]
fn a_shortcut_file_asks_before_it_touches_a_list() {
    let (ui, shell, store) = shell_with_memory_store();
    let count = || store.load().unwrap().settings.shortcuts.len();
    ui.show().unwrap();
    easykey2::offer_shortcut_file(&ui, &shell, b"nothing here");
    assert!(ui.get_shortcut_file_status().contains("ko:không"));

    easykey2::offer_shortcut_file(&ui, &shell, "ko:không\ndc:được".as_bytes());
    assert_eq!(count(), 2, "an empty list takes the file as it is");

    let file = "ko:khác\nvn:Việt Nam".as_bytes();
    easykey2::offer_shortcut_file(&ui, &shell, file);
    assert_eq!(count(), 2);
    assert!(!ui.get_shortcut_file_question().is_empty());
    press_key(ui.window(), slint::platform::Key::Escape);
    assert!(ui.get_shortcut_file_question().is_empty());
    assert_eq!(count(), 2, "Esc changes nothing");

    easykey2::offer_shortcut_file(&ui, &shell, file);
    ui.invoke_shortcut_file_answered(false);
    assert_eq!(count(), 3);
    assert_eq!(shell.settings.borrow().shortcuts[0].replacement, "không");
    assert_eq!(
        ui.get_shortcut_file_status(),
        "Đã nạp 1 mục, 1 mục đã có sẵn"
    );
    easykey2::offer_shortcut_file(&ui, &shell, file);
    ui.invoke_shortcut_file_answered(true);
    assert_eq!(count(), 2);
    assert_eq!(shell.settings.borrow().shortcuts[0].replacement, "khác");
}

#[test]
fn the_convert_keys_are_optional_and_never_the_switch_keys() {
    use easykey2::put_keys;
    let mut settings = easykey2::settings::Settings::default();
    assert!(put_keys(&mut settings, true, "Alt+Z").is_some());
    assert!(put_keys(&mut settings, true, "Ctrl+Shift").is_some());
    assert!(settings.convert_keys.is_empty());
    assert_eq!(put_keys(&mut settings, true, "ctrl+alt+u"), None);
    assert_eq!(settings.convert_keys, "Ctrl+Alt+U");
    assert!(put_keys(&mut settings, false, "Ctrl+Alt+U").is_some());
    assert!(put_keys(&mut settings, false, "").is_some());
    assert_eq!(settings.switch_keys, "Alt+Z");
    assert_eq!(put_keys(&mut settings, false, "Ctrl+Alt+Shift"), None);
    assert_eq!(put_keys(&mut settings, true, ""), None);
    assert!(settings.convert_keys.is_empty());
}

#[test]
fn copied_text_becomes_unicode() {
    use easykey2::settings::Encoding;
    let settings = easykey2::settings::Settings::default();
    let text = "Cộng hoà xã hội chủ nghĩa Việt Nam";
    for encoding in [Encoding::Tcvn3, Encoding::VniWindows] {
        let copied = easykey2::convert::encode(text, encoding);
        let (converted, _) = easykey2::convert_copied(&settings, Some(&copied));
        assert_eq!(converted.as_deref(), Some(text));
    }
    for copied in [None, Some(" "), Some(text), Some("plain")] {
        assert_eq!(easykey2::convert_copied(&settings, copied).0, None);
    }
}

#[test]
fn shortcut_limits_show_localized_errors_and_preserve_existing_list() {
    use easykey2::settings::{UiLanguage, MAX_SHORTCUTS};

    let (ui, shell, store) = shell_with_memory_store();

    // 1. Adding one shortcut past MAX_SHORTCUTS is refused in Vietnamese and English.
    {
        let mut settings = shell.settings.borrow_mut();
        settings.shortcuts = (0..MAX_SHORTCUTS)
            .map(|i| ShortcutEntry {
                trigger: format!("t{i}"),
                replacement: "x".into(),
            })
            .collect();
    }
    shell.save_and_publish();

    ui.invoke_shortcut_add("overflow".into(), "text".into());
    assert_eq!(shell.settings.borrow().shortcuts.len(), MAX_SHORTCUTS);
    assert_eq!(
        store.load().unwrap().settings.shortcuts.len(),
        MAX_SHORTCUTS
    );
    assert!(ui.get_shortcut_error().contains(&MAX_SHORTCUTS.to_string()));
    assert!(ui.get_shortcut_error().contains("tối đa"));

    shell.settings.borrow_mut().ui_language = UiLanguage::English;
    ui.invoke_shortcut_add("overflow".into(), "text".into());
    assert!(ui.get_shortcut_error().contains("at most"));
    assert_eq!(shell.settings.borrow().shortcuts.len(), MAX_SHORTCUTS);

    // 2. Adding one shortcut past MAX_SETTINGS_BYTES is refused in Vietnamese and English.
    {
        let mut settings = shell.settings.borrow_mut();
        settings.ui_language = UiLanguage::Vietnamese;
        let chunk = "a".repeat(3000);
        settings.shortcuts = (0..170)
            .map(|i| ShortcutEntry {
                trigger: format!("b{i}"),
                replacement: chunk.clone(),
            })
            .collect();
    }
    shell.save_and_publish();
    while store.load().unwrap().settings.shortcuts.len() < 180 {
        let next = shell.settings.borrow().shortcuts.len();
        let before = next;
        ui.invoke_shortcut_add(format!("b{next}").into(), "a".repeat(3000).into());
        if shell.settings.borrow().shortcuts.len() == before {
            break;
        }
    }
    let capped = shell.settings.borrow().shortcuts.len();
    assert!(ui.get_shortcut_error().contains("quá lớn"));
    shell.settings.borrow_mut().ui_language = UiLanguage::English;
    ui.invoke_shortcut_add("extra".into(), "a".repeat(3000).into());
    assert!(ui.get_shortcut_error().contains("too large"));
    assert_eq!(shell.settings.borrow().shortcuts.len(), capped);
}

#[test]
fn shortcut_file_import_enforces_limits_and_shows_errors() {
    use easykey2::settings::{UiLanguage, MAX_SHORTCUTS};
    use std::fmt::Write;

    let (ui, shell, store) = shell_with_memory_store();

    // 1. File with > MAX_SHORTCUTS rows is rejected on an empty list.
    let mut too_many = String::new();
    for i in 0..(MAX_SHORTCUTS + 1) {
        let _ = writeln!(too_many, "t{i}:x");
    }
    easykey2::offer_shortcut_file(&ui, &shell, too_many.as_bytes());
    assert!(ui.get_shortcut_file_question().is_empty());
    assert!(ui.get_shortcut_file_status().contains("tối đa"));
    assert!(shell.settings.borrow().shortcuts.is_empty());

    // 2. Add pushes over MAX_SHORTCUTS (refused), while Replace fits (succeeds).
    {
        let mut settings = shell.settings.borrow_mut();
        settings.shortcuts = (0..6000)
            .map(|i| ShortcutEntry {
                trigger: format!("old{i}"),
                replacement: "x".into(),
            })
            .collect();
    }
    shell.save_and_publish();

    let mut five_k = String::new();
    for i in 0..5000 {
        let _ = writeln!(five_k, "new{i}:y");
    }
    easykey2::offer_shortcut_file(&ui, &shell, five_k.as_bytes());
    assert!(!ui.get_shortcut_file_question().is_empty());
    ui.invoke_shortcut_file_answered(false);
    assert!(ui.get_shortcut_file_status().contains("tối đa"));
    assert_eq!(shell.settings.borrow().shortcuts.len(), 6000);
    assert_eq!(store.load().unwrap().settings.shortcuts.len(), 6000);

    easykey2::offer_shortcut_file(&ui, &shell, five_k.as_bytes());
    ui.invoke_shortcut_file_answered(true);
    assert_eq!(shell.settings.borrow().shortcuts.len(), 5000);
    assert_eq!(store.load().unwrap().settings.shortcuts.len(), 5000);

    // 3. File with < MAX_SHORTCUTS entries that exceeds MAX_SETTINGS_BYTES is refused in English.
    shell.settings.borrow_mut().ui_language = UiLanguage::English;
    let mut too_big = String::new();
    let big = "a".repeat(3000);
    for i in 0..200 {
        let _ = writeln!(too_big, "big{i}:{big}");
    }
    easykey2::offer_shortcut_file(&ui, &shell, too_big.as_bytes());
    ui.invoke_shortcut_file_answered(true);
    assert!(ui.get_shortcut_file_status().contains("too large"));
    assert_eq!(shell.settings.borrow().shortcuts.len(), 5000);
}

#[test]
fn failed_load_blocks_shortcut_overwrite_and_reports_error() {
    use easykey2::settings::Settings;

    i_slint_backend_testing::init_no_event_loop();
    let store = Rc::new(MemorySettingsStore::new());
    let original = Settings {
        shortcuts: vec![ShortcutEntry {
            trigger: "ko".into(),
            replacement: "không".into(),
        }],
        ..Settings::default()
    };
    store.save(&original).unwrap();
    store.set_fail_load(true);

    let shell = Rc::new(ShellState::load_detached(
        store.clone(),
        easykey2::words::WordStore::in_memory(),
    ));
    shell.settings.borrow_mut().ui_language = easykey2::settings::UiLanguage::Vietnamese;
    let ui = SettingsWindow::new().unwrap();
    wire_settings_window(&ui, shell.clone());

    store.set_fail_load(false);
    ui.invoke_shortcut_add("dc".into(), "được".into());
    assert!(ui.get_shortcut_error().contains("chưa lưu đè"));
    easykey2::offer_shortcut_file(&ui, &shell, "dc:được\n".as_bytes());
    assert!(ui.get_shortcut_file_status().contains("chưa lưu đè"));
    assert_eq!(store.load().unwrap().settings, original);
}
