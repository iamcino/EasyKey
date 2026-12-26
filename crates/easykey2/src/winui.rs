//! ShellState and Slint callbacks stay on the shell thread. Reactor owns a separate STA.
use super::{cursor, SettingsWindow, Shell};
use easykey_ui_winui3::{Action, Handle, Page, State};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicIsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[derive(Default)]
struct Windows {
    handles: [Option<Handle>; 6],
    starting: bool,
    pending: Option<Page>,
}
thread_local! {static WINDOWS:RefCell<Windows>=RefCell::default();}
thread_local! {static SHELL:RefCell<Option<Rc<Shell>>>=const {RefCell::new(None)};}
pub fn bind_shell(shell: Rc<Shell>) {
    SHELL.with_borrow_mut(|s| *s = Some(shell));
}

// Only accessed on the XAML STA, independently of the Slint event loop.
thread_local! {static LISTENERS:RefCell<[Option<Handle>; 6]>=const {RefCell::new([None,None,None,None,None,None])};}

// The shell's idle check runs on a different thread from Reactor.
static WINDOW_HANDLES: [AtomicIsize; 6] = [const { AtomicIsize::new(0) }; 6];
static TRAY_CLOSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1
}

pub fn is_open() -> bool {
    WINDOW_HANDLES.iter().any(|slot| {
        let hwnd = slot.load(Ordering::Acquire) as HWND;
        !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 }
    })
}

fn palette() -> Option<[[u8; 3]; 4]> {
    cino_ui::windows::contrast_palette().map(|p| {
        [p.window, p.window_text, p.highlight, p.highlight_text]
            .map(|c| [c.red(), c.green(), c.blue()])
    })
}

fn snapshot(ui: &SettingsWindow, page: Page) -> State {
    State {
        page,
        mode: ui.get_mode(),
        input_method: ui.get_input_method(),
        encoding: ui.get_encoding(),
        material: ui.get_material(),
        color_mode: ui.get_color_mode(),
        language: ui.get_ui_language(),
        english: ui.global::<easykey2::Lang>().get_english(),
        dark: ui.global::<easykey2::Theme>().get_dark(),
        season: ui.get_season(),
        reduced_motion: easykey2::windows_reduced_motion(),
        opaque: cino_ui::windows::should_reduce_transparency(),
        text_scale: cino_ui::windows::text_scale_factor(),
        contrast: palette(),
        two_modes: ui.get_only_two_modes(),
        enabled: ui.get_shortcuts_enabled(),
        switch_keys: ui
            .get_switch_keys()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(" + "),
        convert_keys: ui
            .get_convert_keys()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(" + "),
        note: ui.get_typing_note().to_string(),
        version: ui.get_new_version().version.to_string(),
        version_size: ui.get_new_version().size.to_string(),
        version_notes: ui
            .get_new_version()
            .notes
            .iter()
            .map(|n| n.to_string())
            .collect(),
        shortcut_count: ui.get_shortcut_count().to_string(),
        pairs: ui
            .get_shortcut_pairs()
            .iter()
            .map(|p| (p.short.to_string(), p.full.to_string()))
            .collect(),
        flags: [
            ("correct_previous", ui.get_correct_previous()),
            ("private_words", ui.get_private_words()),
            ("learn_corrections", ui.get_learn_corrections()),
            ("match_shortcut_case", ui.get_match_shortcut_case()),
            ("shortcuts_in_english", ui.get_shortcuts_in_english()),
            ("quick_typing", ui.get_quick_typing()),
            ("first_consonants", ui.get_first_consonants()),
            ("last_consonants", ui.get_last_consonants()),
            ("sentence_caps", ui.get_sentence_caps()),
            ("per_app_mode", ui.get_per_app_mode()),
            ("switch_notice", ui.get_switch_notice()),
            ("sounds", ui.get_sounds()),
            ("start_with_windows", ui.get_start_with_windows()),
            ("run_as_admin", ui.get_run_as_admin()),
            ("warn_other_ime", ui.get_warn_other_ime()),
            ("choose_keyboard", ui.get_choose_keyboard()),
            ("tray_icon", ui.get_tray_icon()),
            ("on_desktop", ui.get_on_desktop()),
            ("auto_update", ui.get_auto_update()),
            ("install_updates", ui.get_install_updates()),
            ("modern_marks", ui.get_modern_marks()),
            ("free_mark", ui.get_free_mark()),
            ("combining_marks", ui.get_combining_marks()),
            ("smart_typing", ui.get_smart_typing()),
            ("esc_restore", ui.get_esc_restore()),
            ("app_known", ui.get_app_known()),
            ("update_busy", ui.get_update_busy()),
            ("legacy_found", ui.get_legacy_found()),
            ("legacy_imported", ui.get_legacy_imported()),
            ("legacy_same", ui.get_legacy_same()),
        ]
        .into_iter()
        .collect(),
        values: [
            ("word_count", ui.get_word_count().to_string()),
            ("learned_count", ui.get_learned_count().to_string()),
            ("word_problem", ui.get_word_problem().to_string()),
            ("word_error", ui.get_word_error().to_string()),
            ("word_highlight", ui.get_word_highlight().to_string()),
            ("game_count", ui.get_game_count().to_string()),
            ("off_count", ui.get_off_count().to_string()),
            ("app_error", ui.get_app_error().to_string()),
            ("app_highlight", ui.get_app_highlight().to_string()),
            ("active_app_name", ui.get_active_app_name().to_string()),
            ("input_path", ui.get_input_path().to_string()),
            ("input_path_reason", ui.get_input_path_reason().to_string()),
            ("app_version", ui.get_app_version().to_string()),
            ("update_status", ui.get_update_status().to_string()),
            (
                "shortcut_file_status",
                ui.get_shortcut_file_status().to_string(),
            ),
            (
                "shortcut_file_question",
                ui.get_shortcut_file_question().to_string(),
            ),
            ("shortcut_error", ui.get_shortcut_error().to_string()),
            (
                "shortcut_highlight",
                ui.get_shortcut_highlight().to_string(),
            ),
            ("legacy_preview", ui.get_legacy_preview().to_string()),
            ("version_problem", ui.get_new_version().problem.to_string()),
        ]
        .into_iter()
        .collect(),
        lists: [
            (
                "game_items",
                ui.get_game_items().iter().map(|v| v.to_string()).collect(),
            ),
            (
                "off_items",
                ui.get_off_items().iter().map(|v| v.to_string()).collect(),
            ),
            (
                "word_items",
                ui.get_word_items().iter().map(|v| v.to_string()).collect(),
            ),
            (
                "learned_items",
                ui.get_learned_items()
                    .iter()
                    .map(|v| v.to_string())
                    .collect(),
            ),
        ]
        .into_iter()
        .collect(),
        app_use: ui.get_app_use(),
        season_kind: ui.global::<easykey2::Material>().get_season(),
    }
}
pub fn sync(ui: &SettingsWindow) {
    WINDOWS.with_borrow(|w| {
        for handle in w.handles.iter().flatten() {
            handle.sync(snapshot(ui, Page::Home));
        }
    });
}
fn handle(page: Page) -> Option<Handle> {
    WINDOWS.with_borrow(|w| w.handles[page.slot()].clone())
}
fn hide(page: Page) {
    if let Some(h) = handle(page) {
        h.hide();
    }
}
fn apply(ui: &SettingsWindow, event: Action) {
    match event {
        Action::Int(k, i) => ui.invoke_int_setting_changed(k.into(), i),
        Action::Mode(i) => {
            SHELL.with_borrow(|shell| {
                if let Some(shell) = shell {
                    let mode = easykey2::mode_from_index(i);
                    shell.change_for_front(|settings, front| settings.choose_mode(front, mode));
                    easykey2::apply_settings_to_window(ui, &shell.settings.borrow());
                    ui.invoke_settings_applied();
                    if shell.settings.borrow().sounds {
                        easykey2::look::play_mode(&shell.settings.borrow());
                    }
                }
            });
        }
        Action::Bool(k, v) => ui.invoke_bool_setting_changed(k.into(), v),
        Action::Add(a, b) => ui.invoke_shortcut_add(a.into(), b.into()),
        Action::Edit(old, a, b) => ui.invoke_shortcut_edit(old.into(), a.into(), b.into()),
        Action::Remove(a) => ui.invoke_shortcut_remove(a.into()),
        Action::SwitchKeys => show_page(ui, Page::HotkeySwitch),
        Action::Open => {
            hide(Page::Tray);
            show_page(ui, Page::Home);
        }
        Action::Convert => {
            hide(Page::Tray);
            show_page(ui, Page::Convert);
        }
        Action::OpenPage(page) => show_page(ui, page),
        Action::UpdateNow => {
            hide(Page::Tray);
            ui.invoke_update_now();
        }
        Action::UpdateLater => {
            hide(Page::Tray);
            ui.invoke_update_later();
        }
        Action::Dismiss => hide(Page::Tray),
        Action::UseHere(i) => ui.invoke_use_here(i),
        Action::AppAdd(a, off) => ui.invoke_app_add(a.into(), off),
        Action::AppRemove(a, off) => ui.invoke_app_remove(a.into(), off),
        Action::WordAdd(a, k) => ui.invoke_word_add(a.into(), k),
        Action::WordRemove(a) => ui.invoke_word_remove(a.into()),
        Action::LearnedRemove(a) => ui.invoke_learned_remove(a.into()),
        Action::ShortcutFileAnswer(replace) => {
            ui.set_shortcut_file_question("".into());
            ui.invoke_shortcut_file_answered(replace);
        }
        Action::LegacyImport(undo) => {
            ui.set_legacy_confirm_open(false);
            ui.invoke_import_legacy(undo);
        }
        Action::Command(key) => match key {
            "load_shortcuts" => ui.invoke_load_shortcuts(),
            "save_shortcuts" => ui.invoke_save_shortcuts(),
            "open_shortcut_list" => ui.invoke_open_shortcut_list(),
            "open_game_list" => ui.invoke_open_game_list(),
            "reload_words" => ui.invoke_reload_words(),
            "open_word_folder" => ui.invoke_open_word_folder(),
            "open_spelling" => ui.invoke_open_spelling(),
            "open_portal" => ui.invoke_open_portal(),
            "open_github" => ui.invoke_open_github(),
            "open_gitlab" => ui.invoke_open_gitlab(),
            "check_updates" => ui.invoke_check_updates(),
            "reset_settings" => ui.invoke_reset_settings(),
            "preview_legacy" => ui.invoke_preview_legacy(),
            "dismiss_shortcut_file" => ui.set_shortcut_file_question("".into()),
            _ => tracing::warn!(key, "Unknown WinUI command"),
        },
        Action::ConvertText {
            source,
            from,
            to,
            letter_case,
            strip,
            revision,
        } => {
            let (result, found) = easykey2::convert::compute(&source, from, to, letter_case, strip);
            if let Some(h) = handle(Page::Convert) {
                h.conversion(result, found, revision);
            }
            return;
        }
        Action::ClipboardPaste => {
            if let (Some(h), Some(text)) =
                (handle(Page::Convert), easykey2::files_win::copied_text())
            {
                h.paste(text);
            }
            return;
        }
        Action::ClipboardCopy(text) => {
            let ok = easykey2::files_win::copy_text(&text);
            if let Some(h) = handle(Page::Convert) {
                h.copied(ok);
            }
            return;
        }
        Action::HotkeySave(convert, text) => {
            let error = SHELL.with_borrow(|shell| {
                shell.as_ref().and_then(|shell| {
                    let error =
                        easykey2::put_keys(&mut shell.settings.borrow_mut(), convert, &text);
                    if error.is_none() {
                        shell.save_and_publish();
                        easykey2::apply_settings_to_window(ui, &shell.settings.borrow());
                        ui.invoke_settings_applied();
                    }
                    error
                })
            });
            if let Some(h) = handle(if convert {
                Page::HotkeyConvert
            } else {
                Page::HotkeySwitch
            }) {
                h.hotkey_result(error.clone());
            }
            if error.is_none() {
                let welcome = WINDOW_HANDLES[5].load(Ordering::Acquire) as HWND;
                let page = if !welcome.is_null() && unsafe { IsWindowVisible(welcome) != 0 } {
                    Page::Welcome
                } else {
                    Page::Home
                };
                if let Some(h) = handle(page) {
                    h.activate();
                }
            }
        }
        Action::OnboardingFinish(open, legacy, input, language) => {
            SHELL.with_borrow(|shell| {
                if let Some(shell) = shell {
                    {
                        let mut settings = shell.settings.borrow_mut();
                        settings.input_method = match input {
                            1 => super::InputMethod::Vni,
                            2 => super::InputMethod::SimpleTelex,
                            _ => super::InputMethod::Telex,
                        };
                        settings.ui_language = if language == 2 {
                            super::UiLanguage::English
                        } else {
                            super::UiLanguage::Vietnamese
                        };
                        settings.onboarding_completed = true;
                    }
                    shell.save_and_publish();
                    easykey2::apply_settings_to_window(ui, &shell.settings.borrow());
                    ui.invoke_settings_applied();
                }
            });
            hide(Page::Welcome);
            if open || legacy || !ui.get_tray_icon() {
                show_page(
                    ui,
                    if legacy {
                        Page::ConfirmLegacy
                    } else {
                        Page::Home
                    },
                );
            }
        }
    }
    sync(ui);
}
pub fn show(ui: &SettingsWindow, tray: bool) {
    easykey2::system_win::wait_to_rest();
    let page = if tray { Page::Tray } else { Page::Home };
    if tray {
        let hwnd = WINDOW_HANDLES[1].load(Ordering::Acquire) as HWND;
        if !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 } {
            TRAY_CLOSED.store(now_ms(), Ordering::Release);
            hide(Page::Tray);
            return;
        }
        let last = TRAY_CLOSED.swap(0, Ordering::AcqRel);
        if last != 0 && now_ms().saturating_sub(last) < 400 {
            return;
        }
    }
    show_page(ui, page)
}
pub fn show_page(ui: &SettingsWindow, page: Page) {
    if page == Page::ConfirmLegacy && !ui.get_legacy_imported() {
        ui.invoke_preview_legacy();
    }
    let slot = page.slot();
    WINDOWS.with_borrow_mut(|w| {
        if let Some(h) = &w.handles[slot] {
            h.sync(snapshot(ui, page));
            if slot == 0 && page != Page::Home {
                h.navigate(page);
            }
            h.activate();
            return;
        }
        if w.starting {
            w.pending = Some(page);
            return;
        }
        w.starting = true;
        let state = snapshot(ui, page);
        if let Some(h) = w.handles.iter().flatten().next() {
            if h.another(state) {
                return;
            }
            w.starting = false;
            return;
        }
        let events = ui.as_weak();
        let ready = ui.as_weak();
        let done = ui.as_weak();
        let thread = std::thread::Builder::new()
            .name("EasyKey WinUI".into())
            .spawn(move || {
                let result = easykey_ui_winui3::run(
                    state,
                    false,
                    move |a| {
                        let _ = events.upgrade_in_event_loop(move |ui| apply(&ui, a));
                    },
                    move |handle, page, hwnd| {
                        let slot = page.slot();
                        LISTENERS.with_borrow_mut(|l| l[slot] = Some(handle.clone()));
                        WINDOW_HANDLES[slot].store(hwnd as isize, Ordering::Release);
                        // Called on the owning dispatcher, never from the hook or shell.
                        unsafe {
                            present(hwnd, slot);
                        }
                        let _ = ready.upgrade_in_event_loop(move |ui| {
                            let pending = WINDOWS.with_borrow_mut(|w| {
                                w.handles[slot] = Some(handle);
                                w.starting = false;
                                w.pending.take()
                            });
                            sync(&ui);
                            if let Some(next) = pending {
                                if next != page {
                                    show_page(&ui, next);
                                }
                            }
                        });
                    },
                );
                for slot in &WINDOW_HANDLES {
                    slot.store(0, Ordering::Release);
                }
                if let Err(error) = result {
                    tracing::warn!(%error,"WinUI stopped");
                }
                let _ = done.upgrade_in_event_loop(|_| {
                    WINDOWS.with_borrow_mut(|w| *w = Windows::default())
                });
            });
        if thread.is_err() {
            w.starting = false;
        }
    });
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    slot: usize,
) -> isize {
    if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE) {
        LISTENERS.with_borrow(|l| {
            if let Some(h) = &l[slot] {
                h.preferences(
                    easykey2::windows_reduced_motion(),
                    cino_ui::windows::should_reduce_transparency(),
                    palette(),
                    cino_ui::windows::text_scale_factor(),
                );
            }
        });
    } else if msg == WM_NCDESTROY {
        LISTENERS.with_borrow_mut(|l| l[slot] = None);
        let _ = WINDOW_HANDLES[slot].compare_exchange(
            hwnd as isize,
            0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    if msg == WM_CLOSE || (slot == 1 && msg == WM_ACTIVATE && w & 0xffff == 0) {
        if slot == 1 {
            TRAY_CLOSED.store(now_ms(), Ordering::Release);
        }
        if msg == WM_CLOSE {
            LISTENERS.with_borrow(|l| {
                if let Some(h) = &l[slot] {
                    h.hide();
                }
            });
        }
        ShowWindow(hwnd, SW_HIDE);
        if msg == WM_CLOSE {
            return 0;
        }
    }
    DefSubclassProc(hwnd, msg, w, l)
}
unsafe fn present(hwnd: HWND, slot: usize) {
    SetWindowSubclass(hwnd, Some(window_proc), 1, slot);
    if slot == 1 {
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        };
        // Preserve the client size across removal of the native frame.
        let mut client = RECT::default();
        let has_size = GetClientRect(hwnd, &mut client) != 0;
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let remove =
            (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) as i32;
        SetWindowLongW(hwnd, GWL_STYLE, style & !remove);
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            (ex | WS_EX_TOOLWINDOW as i32) & !(WS_EX_APPWINDOW as i32),
        );
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            client.right - client.left,
            client.bottom - client.top,
            SWP_NOMOVE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_FRAMECHANGED
                | if has_size { 0 } else { SWP_NOSIZE },
        );
        let corners = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corners as *const i32).cast(),
            std::mem::size_of_val(&corners) as u32,
        );
        let rendering = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            (&rendering as *const i32).cast(),
            std::mem::size_of_val(&rendering) as u32,
        );
        if let Some((x, y)) = cursor() {
            let mut rect = RECT::default();
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetWindowRect(hwnd, &mut rect) != 0
                && GetMonitorInfoW(
                    MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
                    &mut info,
                ) != 0
            {
                let r = info.rcWork;
                let (left, top) = easykey2::tray::place_beside(
                    (x, y),
                    (rect.right - rect.left, rect.bottom - rect.top),
                    (r.left, r.top, r.right, r.bottom),
                    0,
                );
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    left,
                    top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

pub fn smoke() {
    // Keep the interactive probe open long enough for a window capture on WARP.
    slint::Timer::single_shot(std::time::Duration::from_secs(20), || {
        use windows_sys::Win32::UI::Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE};
        let mut count = 0;
        // A null array queries the count without changing registrations.
        let result = unsafe {
            GetRegisteredRawInputDevices(
                std::ptr::null_mut(),
                &mut count,
                std::mem::size_of::<RAWINPUTDEVICE>() as u32,
            )
        };
        let ready = WINDOWS.with_borrow(|w| w.handles[0].is_some());
        println!("winui3-smoke: mounted={ready} raw-query={result} registered={count}");
        let _ = slint::quit_event_loop();
    });
}
