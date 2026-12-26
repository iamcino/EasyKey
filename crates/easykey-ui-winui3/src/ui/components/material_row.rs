use super::*;
pub(super) fn icon(l: &mut Layout, r: [i32; 4], name: &str) {
    let name = match name {
        "down" => "chevron-down",
        "left" => "chevron-left",
        "right" => "chevron-right",
        "check" => "checkmark",
        other => other,
    };
    if let Some(b) = icon_assets::bytes(l.canvas.kind, l.canvas.dark, name) {
        image(l, r, b);
    }
}
pub(super) fn draw(
    l: &mut Layout,
    r: [i32; 4],
    name: &str,
    value: &str,
    glyph: Option<&str>,
    keys: Option<&str>,
    expanded: bool,
    msg: Msg,
    rule: bool,
) {
    let [x, y, w, h] = r;
    let start = if glyph.is_some() { 46 } else { 16 };
    if let Some(g) = glyph {
        icon(l, [x + 15, y + 12, 20, 20], g);
    }
    let words = font_metrics::advance(name, 14., 400).ceil() as i32;
    let name_width = words.min(w - start - 40);
    text_offset(
        l,
        [x + start, y, name_width + 2, h],
        name,
        14.,
        400,
        TextAlignment::Left,
        false,
        1.,
    );
    if let Some(keys) = keys {
        key_caps::draw(l, x + w - 14, y + 8, keys);
    } else {
        let vx = start + name_width + 12;
        text_offset(
            l,
            [x + vx, y, (w - vx - 40).max(1), h],
            value,
            14.,
            400,
            TextAlignment::Right,
            true,
            1.,
        );
        icon(
            l,
            [x + w - 30, y + 16, 12, 12],
            if expanded || matches!(&msg, Msg::Choice(_)) {
                "down"
            } else {
                "right"
            },
        );
    }
    if rule {
        let inset = if l.canvas.kind == Kind::Ink {
            14
        } else {
            start
        };
        row_line::draw(
            l,
            [
                x + inset,
                y + h - 2,
                w - inset - if l.canvas.kind == Kind::Ink { 14 } else { 16 },
                4,
            ],
            4,
        );
    }
    hit(l, r, &format!("{name} {value}"), msg);
}
