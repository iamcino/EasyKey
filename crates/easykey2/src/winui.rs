//! ShellState and Slint callbacks stay on the shell thread. Reactor owns a separate STA.
use super::{cursor, SettingsWindow, TrayAction};
use easykey_ui_winui3::{Action, Handle, Page, State};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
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
    handles: [Option<Handle>; 2],
    starting: bool,
    pending: Option<Page>,
}
thread_local! {static WINDOWS:RefCell<Windows>=RefCell::default();}
// Only accessed on the XAML STA, independently of the Slint event loop.
thread_local! {static LISTENERS:RefCell<[Option<Handle>; 2]>=const {RefCell::new([None, None])};}

// The shell's idle check runs on a different thread from Reactor.
static WINDOW_HANDLES: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];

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
        version_notes: ui.get_new_version().notes.iter().map(|n| n.to_string()).collect(),
        shortcut_count: ui.get_shortcut_count().to_string(),
        pairs: ui
            .get_shortcut_pairs()
            .iter()
            .map(|p| (p.short.to_string(), p.full.to_string()))
            .collect(),
    }
}
pub fn sync(ui: &SettingsWindow) {
    WINDOWS.with_borrow(|w| {
        for handle in w.handles.iter().flatten() {
            handle.sync(snapshot(ui, Page::Home));
        }
    });
}
fn apply(ui: &SettingsWindow, event: Action) {
    match event {
        Action::Int(k, i) => ui.invoke_int_setting_changed(k.into(), i),
        Action::Mode(i) => ui.invoke_int_setting_changed("mode".into(), i),
        Action::Bool(k, v) => ui.invoke_bool_setting_changed(k.into(), v),
        Action::Add(a, b) => ui.invoke_shortcut_add(a.into(), b.into()),
        Action::Edit(old, a, b) => ui.invoke_shortcut_edit(old.into(), a.into(), b.into()),
        Action::Remove(a) => ui.invoke_shortcut_remove(a.into()),
        Action::SwitchKeys => {
            easykey2::system_win::make_windows();
            ui.invoke_change_switch_keys();
        }
        Action::Open => ui.invoke_tray_action(TrayAction::ShowSettings.as_i32()),
        Action::Convert => ui.invoke_open_convert(),
        Action::UpdateNow => ui.invoke_update_now(),
        Action::UpdateLater => ui.invoke_update_later(),
        Action::Dismiss => {}
    }
    sync(ui);
}
pub fn show(ui: &SettingsWindow, tray: bool) {
    easykey2::system_win::wait_to_rest();
    let page = if tray { Page::Tray } else { Page::Home };
    WINDOWS.with_borrow_mut(|w| {
        if let Some(h) = &w.handles[tray as usize] {
            h.sync(snapshot(ui, page));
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
                        let tray = page == Page::Tray;
                        LISTENERS.with_borrow_mut(|l| l[tray as usize] = Some(handle.clone()));
                        WINDOW_HANDLES[tray as usize].store(hwnd as isize, Ordering::Release);
                        // Called on the owning dispatcher, never from the hook or shell.
                        unsafe {
                            present(hwnd, tray);
                        }
                        let _ = ready.upgrade_in_event_loop(move |ui| {
                            let pending = WINDOWS.with_borrow_mut(|w| {
                                w.handles[tray as usize] = Some(handle);
                                w.starting = false;
                                w.pending.take()
                            });
                            sync(&ui);
                            if let Some(next) = pending {
                                if next != page {
                                    show(&ui, next == Page::Tray);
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
    tray: usize,
) -> isize {
    if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE) {
        LISTENERS.with_borrow(|l| {
            if let Some(h) = &l[tray] {
                h.preferences(
                    easykey2::windows_reduced_motion(),
                    cino_ui::windows::should_reduce_transparency(),
                    palette(),
                    cino_ui::windows::text_scale_factor(),
                );
            }
        });
    } else if msg == WM_NCDESTROY {
        LISTENERS.with_borrow_mut(|l| l[tray] = None);
        let _ = WINDOW_HANDLES[tray].compare_exchange(
            hwnd as isize,
            0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
    if msg == WM_CLOSE || (tray != 0 && msg == WM_ACTIVATE && w & 0xffff == 0) {
        ShowWindow(hwnd, SW_HIDE);
        if msg == WM_CLOSE {
            return 0;
        }
    }
    DefSubclassProc(hwnd, msg, w, l)
}
unsafe fn present(hwnd: HWND, tray: bool) {
    SetWindowSubclass(hwnd, Some(window_proc), 1, tray as usize);
    if tray {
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
