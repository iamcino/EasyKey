use super::*;
// Matches controls.slint: top/bottom 6, content at least 34; subtitles wrap.
pub(super) fn height(title: &str, subtitle: &str, words_width: i32) -> i32 {
    // Use Be Vietnam Pro metrics approximated from source em size; XAML text
    // wraps rather than drawing into the action at the right.
    let title_lines = font_metrics::wrap_lines(title, 14., 500, words_width as f32);
    let sub_lines = font_metrics::wrap_lines(subtitle, 12., 400, words_width as f32);
    12 + 34.max(title_lines * 20 + sub_lines * 17)
}
pub(super) fn words(l: &mut Layout, r: [i32; 4], title: &str, subtitle: &str, action_width: i32) {
    let [x, y, w, h] = r;
    let tw = w - 16 - 14 - action_width;
    if subtitle.is_empty() {
        text(
            l,
            [x + 16, y + 6, tw, h - 12],
            title,
            14.,
            500,
            TextAlignment::Left,
            false,
        );
    } else {
        let sub_h = (h - 32).max(17);
        text(
            l,
            [x + 16, y + 5, tw, h - sub_h - 9],
            title,
            14.,
            500,
            TextAlignment::Left,
            false,
        );
        text(
            l,
            [x + 16, y + h - sub_h - 5, tw, sub_h],
            subtitle,
            12.,
            400,
            TextAlignment::Left,
            true,
        );
    }
}
pub(super) use super::easykey_toggle_row::toggle;
pub(super) fn action(
    l: &mut Layout,
    r: [i32; 4],
    title: &str,
    subtitle: &str,
    button: &str,
    msg: Msg,
) {
    let [x, y, w, h] = r;
    let bw = (font_metrics::advance(button, 14., 500).ceil() as i32 + 36).clamp(64, 190);
    words(l, r, title, subtitle, bw + 12);
    l.button(
        [x + w - 14 - bw, y + (h - 36) / 2, bw, 36],
        button,
        msg,
        Some(false),
    );
}
