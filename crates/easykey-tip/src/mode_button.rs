//! The mode beside "VIE" in the taskbar. Windows takes it from the text
//! service of the app in front; a click asks the shell for the next mode.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use windows::core::{implement, IUnknown, Interface, Ref, Result, BOOL, BSTR, GUID, PCWSTR};
use windows::Win32::Foundation::{
    E_FAIL, E_INVALIDARG, E_NOTIMPL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    GetWindowLongPtrW, PostMessageW, SetWindowLongPtrW, GWLP_USERDATA, GWLP_WNDPROC, HICON,
    HWND_MESSAGE, ICONINFO, SM_CXSMICON, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
};

use crate::com::{wide, CLSID_TIP};
use crate::ipc::SettingsSnapshot;
use crate::mode_mark::{cover, ModeMark};

const SINK_COOKIE: u32 = 1;
const MODE_CHANGED: u32 = WM_APP + 1;

/// The windows to tell about new settings, one for each button.
static LISTENERS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// The shell sent settings. Called on the pipe thread.
pub fn settings_changed() {
    let Ok(listeners) = LISTENERS.lock() else {
        return;
    };
    for window in listeners.iter() {
        let window = HWND(*window as *mut _);
        let _ = unsafe { PostMessageW(Some(window), MODE_CHANGED, WPARAM(0), LPARAM(0)) };
    }
}

fn mark_for(settings: Option<SettingsSnapshot>) -> ModeMark {
    match settings {
        Some(s) if s.pass_through || !s.enabled || s.mode == "e" => ModeMark::English,
        Some(s) if s.mode == "ev" => ModeMark::Mixed,
        _ => ModeMark::Vietnamese,
    }
}

#[implement(ITfLangBarItemButton, ITfSource)]
struct ModeButton {
    sink: RefCell<Option<ITfLangBarItemSink>>,
    shown: Cell<ModeMark>,
}

/// The button of one thread, from activation to deactivation.
pub struct Shown {
    manager: ITfLangBarItemMgr,
    button: ITfLangBarItemButton,
    listener: HWND,
}

impl Shown {
    /// `None` where the host has no place for it: typing goes on without.
    pub fn new(threads: &ITfThreadMgr) -> Option<Self> {
        let manager: ITfLangBarItemMgr = threads.cast().ok()?;
        let button: ITfLangBarItemButton = ModeButton {
            sink: RefCell::new(None),
            shown: Cell::new(mark_for(crate::com::settings_feed().latest())),
        }
        .into();
        unsafe { manager.AddItem(&button) }.ok()?;
        let listener = listen(&button).unwrap_or_default();
        Some(Shown {
            manager,
            button,
            listener,
        })
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if !self.listener.is_invalid() {
            if let Ok(mut listeners) = LISTENERS.lock() {
                listeners.retain(|window| *window != self.listener.0 as isize);
            }
            // The window holds a borrowed pointer to the button.
            unsafe {
                SetWindowLongPtrW(self.listener, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.listener);
            }
        }
        let _ = unsafe { self.manager.RemoveItem(&self.button) };
    }
}

/// An unseen window on this thread, because the button may only be told from
/// here. Of a class Windows has already: one of ours would outlive the DLL.
fn listen(button: &ITfLangBarItemButton) -> Option<HWND> {
    unsafe {
        let class = wide("STATIC");
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .ok()?;
        SetWindowLongPtrW(window, GWLP_USERDATA, button.as_raw() as _);
        SetWindowLongPtrW(window, GWLP_WNDPROC, on_message as *const () as _);
        LISTENERS.lock().ok()?.push(window.0 as isize);
        Some(window)
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == MODE_CHANGED {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut std::ffi::c_void;
        let _ = std::panic::catch_unwind(|| {
            if let Some(button) = unsafe { ITfLangBarItemButton::from_raw_borrowed(&raw) } {
                if let Ok(button) = button.cast_object_ref::<ModeButton>() {
                    button.look_again();
                }
            }
        });
        return LRESULT(0);
    }
    DefWindowProcW(window, message, wparam, lparam)
}

impl ModeButton {
    fn look_again(&self) {
        let mark = mark_for(crate::com::settings_feed().latest());
        if self.shown.replace(mark) == mark {
            return;
        }
        let sink = self.sink.borrow().clone();
        if let Some(sink) = sink {
            let _ = unsafe { sink.OnUpdate(TF_LBI_ICON | TF_LBI_TOOLTIP | TF_LBI_TEXT) };
        }
    }

    fn name(&self) -> &'static str {
        match self.shown.get() {
            ModeMark::Vietnamese => "V",
            ModeMark::Mixed => "EV",
            ModeMark::English => "E",
        }
    }
}

impl ITfLangBarItem_Impl for ModeButton_Impl {
    fn GetInfo(&self, info: *mut TF_LANGBARITEMINFO) -> Result<()> {
        let mut description = [0u16; 32];
        for (to, from) in description.iter_mut().zip("EasyKey".encode_utf16()) {
            *to = from;
        }
        if info.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let value = TF_LANGBARITEMINFO {
            clsidService: CLSID_TIP,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
            ulSort: 0,
            szDescription: description,
        };
        unsafe { info.write(value) };
        Ok(())
    }
    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }
    fn Show(&self, _show: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        Ok(BSTR::from(format!("EasyKey: {}", self.name())))
    }
}

impl ITfLangBarItemButton_Impl for ModeButton_Impl {
    fn OnClick(&self, click: TfLBIClick, _at: &POINT, _area: *const RECT) -> Result<()> {
        if click == TF_LBI_CLK_LEFT {
            crate::ipc::ask_for_next_mode();
        }
        Ok(())
    }
    fn InitMenu(&self, _menu: Ref<ITfMenu>) -> Result<()> {
        Ok(())
    }
    fn OnMenuSelect(&self, _id: u32) -> Result<()> {
        Ok(())
    }
    fn GetIcon(&self) -> Result<HICON> {
        icon(self.shown.get())
    }
    fn GetText(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.name()))
    }
}

impl ITfSource_Impl for ModeButton_Impl {
    fn AdviseSink(&self, kind: *const GUID, sink: Ref<IUnknown>) -> Result<u32> {
        if kind.is_null() || unsafe { *kind } != ITfLangBarItemSink::IID {
            return Err(E_INVALIDARG.into());
        }
        *self.sink.borrow_mut() = Some(sink.ok()?.cast()?);
        Ok(SINK_COOKIE)
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        if cookie != SINK_COOKIE {
            return Err(E_INVALIDARG.into());
        }
        *self.sink.borrow_mut() = None;
        Ok(())
    }
}

/// Black on a light taskbar, white on a dark one. Windows owns the icon then.
fn icon(mark: ModeMark) -> Result<HICON> {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    let ink = if taskbar_is_light() { 0 } else { 255 };
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let cover = cover(mark, size as usize);
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            let _ = DeleteObject(color.into());
            return Err(E_FAIL.into());
        }
        let pixels = std::slice::from_raw_parts_mut(bits as *mut [u8; 4], cover.len());
        for (pixel, alpha) in pixels.iter_mut().zip(cover) {
            *pixel = [ink, ink, ink, alpha];
        }
        // All clear: the alpha of the picture decides. Rows are whole words.
        let clear = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(clear.as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn taskbar_is_light() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("SystemUsesLightTheme");
    let (mut value, mut size) = (0u32, 4u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    read.is_ok() && value != 0
}
