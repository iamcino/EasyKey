//! Shows the switch notice (Windows edge of [`crate::notice`]) and beeps.
//!
//! A layered window that never takes the focus or a click: the person is
//! typing in the app below it.

use crate::notice::draw_pill;
use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    GetMonitorInfoW, MonitorFromWindow, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FW_SEMIBOLD, HDC, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, TRANSPARENT,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, ShowWindow, UpdateLayeredWindow, MB_OK,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const SHOWN_FOR: Duration = Duration::from_millis(1100);
/// For a sentence.
const TOLD_FOR: Duration = Duration::from_secs(5);

pub fn beep() {
    unsafe { MessageBeep(MB_OK) };
}

/// One pill window, made on first use and hidden between notices. Create
/// and use it on the thread that runs the message loop.
#[derive(Default)]
pub struct SwitchNotice {
    window: RefCell<Option<Window>>,
    hide: slint::Timer,
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

impl SwitchNotice {
    /// Show `text` near the bottom of the screen the person is typing on.
    pub fn show(&self, text: &str, dark: bool) {
        self.show_for(text, dark, SHOWN_FOR);
    }

    /// The same, long enough to read a sentence.
    pub fn tell(&self, text: &str, dark: bool) {
        self.show_for(text, dark, TOLD_FOR);
    }

    fn show_for(&self, text: &str, dark: bool, time: Duration) {
        let mut slot = self.window.borrow_mut();
        if slot.is_none() {
            *slot = create_window();
        }
        let Some(window) = slot.as_ref().map(|window| window.0) else {
            return;
        };
        if !paint(window, text, dark) {
            return;
        }
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        let address = window as usize;
        self.hide
            .start(slint::TimerMode::SingleShot, time, move || {
                unsafe { ShowWindow(address as HWND, SW_HIDE) };
            });
    }
}

impl Drop for SwitchNotice {
    fn drop(&mut self) {
        self.hide.stop();
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn create_window() -> Option<Window> {
    let class = wide("STATIC");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    (!window.is_null()).then_some(Window(window))
}

/// A 32-bit top-down bitmap selected into a device context of its own.
struct Canvas {
    dc: HDC,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u8,
    len: usize,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Canvas {
                dc,
                bitmap,
                old: SelectObject(dc, bitmap),
                bits: bits.cast(),
                len: (width * height * 4) as usize,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the bitmap lives as long as self and has `len` bytes.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn paint(window: HWND, text: &str, dark: bool) -> bool {
    let text = wide(text);
    unsafe {
        let front = GetForegroundWindow();
        let dpi = match GetDpiForWindow(front) {
            0 => GetDpiForSystem(),
            dpi => dpi,
        } as i32;
        let scaled = |points: i32| points * dpi / 96;

        let face = wide("Segoe UI");
        let font = CreateFontW(
            -scaled(18),
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        let mut area = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        {
            let Some(measure) = Canvas::new(1, 1) else {
                DeleteObject(font);
                return false;
            };
            let old = SelectObject(measure.dc, font);
            DrawTextW(
                measure.dc,
                text.as_ptr(),
                -1,
                &mut area,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(measure.dc, old);
        }
        let size = SIZE {
            cx: area.right + scaled(40),
            cy: scaled(40),
        };
        let Some(mut canvas) = Canvas::new(size.cx, size.cy) else {
            DeleteObject(font);
            return false;
        };
        // White on black with plain anti-aliasing: any channel is the ink.
        let old = SelectObject(canvas.dc, font);
        SetBkMode(canvas.dc, TRANSPARENT as i32);
        SetTextColor(canvas.dc, 0x00FF_FFFF);
        area = RECT {
            left: 0,
            top: 0,
            right: size.cx,
            bottom: size.cy,
        };
        DrawTextW(
            canvas.dc,
            text.as_ptr(),
            -1,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(canvas.dc, old);
        DeleteObject(font);
        let ink: Vec<u8> = canvas.pixels().chunks(4).map(|pixel| pixel[1]).collect();
        let picture = draw_pill(size.cx as usize, size.cy as usize, &ink, dark);
        canvas.pixels().copy_from_slice(&picture);

        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY),
            &mut monitor,
        );
        let work = monitor.rcWork;
        let place = POINT {
            x: (work.left + work.right - size.cx) / 2,
            y: work.bottom - size.cy - scaled(48),
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            window,
            std::ptr::null_mut(),
            &place,
            &size,
            canvas.dc,
            &source,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_can_be_painted() {
        let window = create_window().expect("a layered window");
        assert!(paint(window.0, "Tiếng Việt", true));
        assert!(paint(window.0, "Simple Telex", false));
    }
}
