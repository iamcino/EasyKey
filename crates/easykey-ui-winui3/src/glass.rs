use windows::Win32::{
    Foundation::{COLORREF, HWND},
    UI::WindowsAndMessaging::*,
};

// Reactor 0.101 puts an opaque XAML island behind the premultiplied panel.
// DWM blends the live HWND (including text) with whatever is behind it.
// Never sample the desktop. Only undo the style we installed.
pub(crate) fn set_clear(raw: *mut std::ffi::c_void, clear: bool) -> bool {
    let hwnd = HWND(raw);
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_LAYERED.0 as i32;
        if clear {
            if style & flag != 0 {
                return false;
            }
            SetWindowLongW(hwnd, GWL_EXSTYLE, style | flag);
            if SetLayeredWindowAttributes(hwnd, COLORREF(0), 220, LWA_ALPHA).is_ok() {
                return true;
            }
        } else {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, style & !flag);
    }
    false
}
