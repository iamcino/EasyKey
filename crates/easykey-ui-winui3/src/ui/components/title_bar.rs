use super::*;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub(in crate::ui) fn prepare(raw: *mut std::ffi::c_void) {
    unsafe {
        let hwnd = HWND(raw);
        let mut rect = windows::Win32::Foundation::RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let _ = SetWindowLongW(
            hwnd,
            GWL_STYLE,
            style & !((WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZEBOX).0 as i32),
        );
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}
macro_rules! logo {
    ($name:literal,$dark:expr) => {
        if $dark {
            include_bytes!(concat!("../../../../../assets/logo/", $name, "-dark.png")).as_slice()
        } else {
            include_bytes!(concat!("../../../../../assets/logo/", $name, "-light.png")).as_slice()
        }
    };
}
pub(in crate::ui) fn draw(s: &State, l: &mut Layout) {
    let d = s.dark;
    let b = match s.material {
        1 => logo!("glass", d),
        2 => logo!("paper", d),
        3 => logo!("ink", d),
        4 => logo!("christmas", d),
        5 => logo!("tet", d),
        6 => logo!("cinder", d),
        _ => logo!("porcelain", d),
    };
    let sender = l.cx.sender();
    l.controls.push(
        Border::new()
            .background(Color::transparent())
            .width(l.length(348))
            .height(l.length(36))
            .margin(l.at(0, 0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .on_pointer_pressed(RoutedCallback::new(move |p: PointerEventInfo| {
                if p.is_left_button_pressed {
                    let _ = sender.send(Msg::Drag);
                    true
                } else {
                    false
                }
            }))
            .into(),
    );
    image(l, [20, 6, 24, 24], b);
    text(
        l,
        [54, 0, 126, 36],
        "EasyKey",
        14.,
        500,
        TextAlignment::Left,
        false,
    );
    material_row::icon(l, [361, 8, 20, 20], "minimize");
    material_row::icon(l, [407, 8, 20, 20], "close");
    hit(
        l,
        [348, 0, 46, 36],
        tr(s, "Thu nhỏ", "Minimize"),
        Msg::Minimize,
    );
    hit(l, [394, 0, 46, 36], tr(s, "Đóng", "Close"), Msg::Hide);
}
