use super::*;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub(in crate::ui) fn prepare(raw: *mut std::ffi::c_void) {
    unsafe {
        let hwnd = HWND(raw);
        let mut rect = windows::Win32::Foundation::RECT::default();
        let known = GetClientRect(hwnd, &mut rect).is_ok();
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
            SWP_NOMOVE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_FRAMECHANGED
                | if known {
                    SET_WINDOW_POS_FLAGS(0)
                } else {
                    SWP_NOSIZE
                },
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
pub(super) fn material_logo(s: &State) -> &'static [u8] {
    let d = s.dark;
    match s.material {
        1 => logo!("glass", d),
        2 => logo!("paper", d),
        3 => logo!("ink", d),
        4 => logo!("christmas", d),
        5 => logo!("tet", d),
        6 => logo!("cinder", d),
        _ => logo!("porcelain", d),
    }
}
pub(in crate::ui) fn draw(s: &State, l: &mut Layout) {
    let b = material_logo(s);
    let w = super::super::size(s.page).0 as i32;
    let auxiliary = s.page.slot() > 1;
    let h = if auxiliary { 44 } else { 36 };
    let buttons = if auxiliary { 46 } else { 92 };
    let sender = l.cx.sender();
    l.controls.push(
        Border::new()
            .background(Color::transparent())
            .width(l.length(w - buttons))
            .height(l.length(h))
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
    if auxiliary {
        text_offset(
            l,
            [0, 0, w, h],
            if s.page == Page::Convert {
                tr(s, "Chuyển mã", "Convert text")
            } else {
                "EasyKey"
            },
            14.,
            600,
            TextAlignment::Center,
            false,
            2.5,
        );
    } else {
        image(l, [20, 6, 24, 24], b);
        text_offset(
            l,
            [54, 0, 126, 36],
            "EasyKey",
            14.,
            600,
            TextAlignment::Left,
            false,
            2.5,
        );
        material_row::icon(l, [w - 79, 8, 20, 20], "minimize");
        hit(
            l,
            [w - 92, 0, 46, h],
            tr(s, "Thu nhỏ", "Minimize"),
            Msg::Minimize,
        );
    }
    material_row::icon(l, [w - 33, (h - 20) / 2, 20, 20], "close");
    hit(l, [w - 46, 0, 46, h], tr(s, "Đóng", "Close"), Msg::Hide);
    if l.split {
        l.fixed_controls.append(&mut l.controls);
        l.offset = 36;
    }
}
