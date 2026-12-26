use super::*;
pub(super) fn icon(l: &mut Layout, r: [i32; 4], name: &str) {
    let name = match name {
        "down" => "chevron-down",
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
    text(
        l,
        [x + start, y, w - start - 38, h],
        name,
        14.,
        400,
        TextAlignment::Left,
        false,
    );
    if let Some(keys) = keys {
        key_caps::draw(l, x + w - 14, y + 8, keys);
    } else {
        text(
            l,
            [x + start + 70, y, w - start - 110, h],
            value,
            12.,
            400,
            TextAlignment::Right,
            true,
        );
        icon(
            l,
            [x + w - 30, y + 16, 12, 12],
            if expanded { "down" } else { "right" },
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
