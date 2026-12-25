//! Shows the switch notice (Windows edge of [`crate::notice`]).
//!
//! A layered window that never takes the focus or a click: the person is
//! typing in the app below it.

use crate::notice::{self, Badge, Ink, Look};
use crate::settings::{Mode, Settings};
use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    GetMonitorInfoW, MonitorFromWindow, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, FW_NORMAL,
    FW_SEMIBOLD, HDC, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, TRANSPARENT,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, ShowWindow, UpdateLayeredWindow, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const SHOWN_FOR: Duration = Duration::from_millis(1100);
/// For a sentence.
const TOLD_FOR: Duration = Duration::from_secs(5);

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
    /// Show the mode in use near the bottom of the screen the person is
    /// typing on.
    pub fn show(&self, settings: &Settings, look: Look) {
        let card = Card {
            badge: Some((
                notice::badge_text(settings.mode),
                settings.mode != Mode::English,
            )),
            title: notice::mode_text(settings),
            detail: Some(&notice::detail_text(settings)),
        };
        self.show_for(&card, look, SHOWN_FOR);
    }

    /// A sentence, long enough to read it.
    pub fn tell(&self, text: &str, look: Look) {
        let card = Card {
            badge: None,
            title: text,
            detail: None,
        };
        self.show_for(&card, look, TOLD_FOR);
    }

    fn show_for(&self, card: &Card, look: Look, time: Duration) {
        if full_screen() {
            return;
        }
        let mut slot = self.window.borrow_mut();
        if slot.is_none() {
            *slot = create_window();
        }
        let Some(window) = slot.as_ref().map(|window| window.0) else {
            return;
        };
        if !paint(window, card, look) {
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

/// What a card says.
struct Card<'a> {
    /// The letters on the tile, and if it has the accent colour.
    badge: Option<(&'a str, bool)>,
    title: &'a str,
    detail: Option<&'a str>,
}

impl Drop for SwitchNotice {
    fn drop(&mut self) {
        self.hide.stop();
    }
}

/// A game, a film or a presentation has the whole screen.
pub(crate) fn full_screen() -> bool {
    let mut state = 0;
    let asked = unsafe { SHQueryUserNotificationState(&mut state) };
    asked >= 0
        && matches!(
            state,
            QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
        )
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

/// Letters are drawn this much larger and then brought to size.
const TIMES: usize = 4;

/// `text` in the font of Windows, `size` pixels high.
fn draw_text(text: &str, size: f32, weight: u32) -> Option<Ink> {
    let text = wide(text);
    let face = wide("Segoe UI");
    unsafe {
        let font = CreateFontW(
            -(size * TIMES as f32).round() as i32,
            0,
            0,
            0,
            weight as i32,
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
        let ink = draw_with(font, &text);
        DeleteObject(font);
        ink
    }
}

unsafe fn draw_with(font: *mut c_void, text: &[u16]) -> Option<Ink> {
    let mut area: RECT = std::mem::zeroed();
    let measure = Canvas::new(1, 1)?;
    let old = SelectObject(measure.dc, font);
    DrawTextW(
        measure.dc,
        text.as_ptr(),
        -1,
        &mut area,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(measure.dc, old);
    let whole = |length: i32| (length.max(1) as usize).next_multiple_of(TIMES);
    let (width, height) = (whole(area.right), whole(area.bottom));
    let mut canvas = Canvas::new(width as i32, height as i32)?;
    // White on black with plain anti-aliasing: any channel is the ink.
    let old = SelectObject(canvas.dc, font);
    SetBkMode(canvas.dc, TRANSPARENT as i32);
    SetTextColor(canvas.dc, 0x00FF_FFFF);
    DrawTextW(
        canvas.dc,
        text.as_ptr(),
        -1,
        &mut area,
        DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(canvas.dc, old);
    let larger: Vec<u8> = canvas.pixels().chunks(4).map(|pixel| pixel[1]).collect();
    Some(Ink::from_larger(width, height, TIMES, &larger))
}

/// The picture of `card`: width, height and pixels.
fn picture(card: &Card, look: Look, scale: f32) -> Option<(usize, usize, Vec<u8>)> {
    let badge = match card.badge {
        Some((letters, accent)) => Some(Badge {
            ink: draw_text(letters, notice::BADGE_SIZE * scale, FW_SEMIBOLD)?,
            accent,
        }),
        None => None,
    };
    let title_size = match card.badge {
        Some(_) => notice::TITLE_SIZE,
        None => notice::DETAIL_SIZE + 1.0,
    };
    let title = draw_text(card.title, title_size * scale, FW_SEMIBOLD)?;
    let detail = match card.detail {
        Some(text) => Some(draw_text(text, notice::DETAIL_SIZE * scale, FW_NORMAL)?),
        None => None,
    };
    Some(notice::draw_card(
        scale,
        badge.as_ref(),
        &title,
        detail.as_ref(),
        look,
    ))
}

fn paint(window: HWND, card: &Card, look: Look) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let dpi = match GetDpiForWindow(front) {
            0 => GetDpiForSystem(),
            dpi => dpi,
        } as i32;
        let scaled = |points: i32| points * dpi / 96;
        let Some((width, height, pixels)) = picture(card, look, dpi as f32 / 96.0) else {
            return false;
        };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let Some(mut canvas) = Canvas::new(size.cx, size.cy) else {
            return false;
        };
        canvas.pixels().copy_from_slice(&pixels);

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
        let look = |dark| Look {
            dark,
            paper: [0xFC; 3],
            ink: [0x1A; 3],
            soft_ink: [0x5C; 3],
            radius: 12.0,
            tile_radius: 9.0,
            accent: [0, 0x5F, 0xB8],
            on_accent: [0xFF; 3],
        };
        let card = Card {
            badge: Some(("EV", true)),
            title: "Anh-Việt",
            detail: Some("Telex · Unicode"),
        };
        assert!(paint(window.0, &card, look(true)));
        let sentence = Card {
            badge: None,
            title: "EasyKey Legacy đang chạy",
            detail: None,
        };
        assert!(paint(window.0, &sentence, look(false)));
    }
}
