use super::*;
pub(super) fn draw(s: &State, l: &mut Layout, y: i32) -> i32 {
    let h = if s.note.is_empty() {
        98
    } else {
        98.max(18 + 38 + font_metrics::wrap_lines(&s.note, 12., 400, 174.) * 17 + 18)
    };
    layer(l, Part::Card, [24, y, 392, h], false, false, 1, None);
    let modes = modes(s);
    let pw = 14 + modes.len() as i32 * 48 + (modes.len() as i32 - 1) * 4;
    let px = 416 - pw - 18;
    let py = y + (h - 60) / 2;
    let name_y = y + if s.note.is_empty() { 0 } else { 18 };
    let name_h = if s.note.is_empty() { h } else { 38 };
    // Keep every name mounted so the XAML transitions can track the old and
    // new label. The rest state is exactly the selected label.
    for i in modes.iter().copied() {
        let show = i == s.mode;
        let shift = if show {
            0.
        } else if i < s.mode {
            -8.
        } else {
            8.
        };
        let duration = if l.motion { 260 } else { 0 };
        l.controls.push(
            Border::new()
                .width(l.length(px - 58))
                .height(l.length(name_h))
                .margin(l.at(44, name_y + 1))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .opacity(if show { 1. } else { 0. })
                .opacity_transition(std::time::Duration::from_millis(if l.motion {
                    90
                } else {
                    0
                }))
                .translation(0., shift)
                .translation_transition(std::time::Duration::from_millis(duration))
                .is_hit_test_visible(false)
                .content(
                    TextBlock::new()
                        .text(mode_name(s, i))
                        .font_family(font(500))
                        .font_weight(FontWeight::MEDIUM)
                        .font_size(27.)
                        .character_spacing(-29)
                        .foreground(ink(&l.canvas, false))
                        .vertical_alignment(VerticalAlignment::Center),
                )
                .into(),
        );
    }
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
