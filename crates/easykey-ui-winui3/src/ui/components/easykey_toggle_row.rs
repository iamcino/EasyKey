use super::*;
pub(super) fn toggle(l: &mut Layout, r: [i32; 4], title: &str, subtitle: &str, on: bool, msg: Msg) {
    let [x, y, w, h] = r;
    easykey_row::words(l, r, title, subtitle, 58);
    material_switch::face(l, [x + w - 14 - 46, y + (h - 26) / 2, 46, 26], on);
    toggle_hit(
        l,
        r,
        title,
        on,
        Msg::Pulse([x + w - 14 - 46, y + (h - 26) / 2, 46, 26], Box::new(msg)),
    );
}
