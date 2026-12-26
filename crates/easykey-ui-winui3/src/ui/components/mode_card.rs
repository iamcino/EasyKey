use super::*;
pub(super) fn draw(s: &State, l: &mut Layout, y: i32) -> i32 {
    let h = if s.note.is_empty() { 98 } else { 118 };
    layer(l, Part::Card, [24, y, 392, h], false, false, 1, None);
    let modes = modes(s);
    let pw = 14 + modes.len() as i32 * 48 + (modes.len() as i32 - 1) * 4;
    let px = 416 - pw - 18;
    let py = y + (h - 60) / 2;
    text(
        l,
        [
            44,
            y + if s.note.is_empty() { 0 } else { 18 },
            px - 58,
            if s.note.is_empty() { h } else { 38 },
        ],
        mode_name(s, s.mode),
        27.,
        500,
        TextAlignment::Left,
        false,
    );
    if !s.note.is_empty() {
        text(
            l,
            [45, y + 56, px - 55, 42],
            &s.note,
            12.,
            400,
            TextAlignment::Left,
            true,
        );
    }
    if l.canvas.kind != Kind::Ink {
        layer(
            l,
            Part::Well,
            [px, py, pw, 60],
            false,
            false,
            2,
            Some(crate::theme::theme(l.canvas.kind, l.canvas.dark).radii[2] + 4.),
        );
    }
    for (n, i) in modes.into_iter().enumerate() {
        let r = [px + 7 + n as i32 * 52, py + 6, 48, 47];
        l.button(
            r,
            ["V", "EV", "E"][i as usize],
            int("mode", i),
            Some(s.mode == i),
        );
        if let Some((_, q)) = l.canvas.layers.last_mut() {
            q.seed = n as u32 + 3;
        }
    }
    h
}
