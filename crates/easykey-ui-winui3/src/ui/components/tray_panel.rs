use super::*;
pub(in crate::ui) fn height(s: &State) -> u32 {
    (380 + if s.note.is_empty() { 0 } else { 40 } + if s.version.is_empty() { 0 } else { 120 }
        - if s.two_modes { 45 } else { 0 }) as u32
}
pub(in crate::ui) fn draw(s: &State, l: &mut Layout) {
    let note = if s.note.is_empty() { 0 } else { 12 }; // source header: 76px or 88px
    let h =
        316 + note + if s.version.is_empty() { 0 } else { 120 } - if s.two_modes { 45 } else { 0 };
    layer(l, Part::Card, [24, 24, 320, h], false, false, 7, None);
    layer(l, Part::Scene, [24, 24, 320, 75], false, false, 1, Some(0.));
    text(
        l,
        [40, 44, 156, 34],
        mode_name(s, s.mode),
        24.,
        500,
        TextAlignment::Left,
        false,
    );
    key_caps::draw(l, 328, 47, &s.switch_keys);
    if note != 0 {
        text(
            l,
            [40, 78, 288, 20],
            &s.note,
            12.,
            400,
            TextAlignment::Left,
            true,
        );
    }
    let mut y = 100 + note;
    for (n, i) in modes(s).into_iter().enumerate() {
        if s.mode == i {
            layer(l, Part::Well, [32, y, 304, 44], false, false, 8, None);
        }
        l.button(
            [42, y + 6, 36, 32],
            ["V", "EV", "E"][i as usize],
            Msg::Event(Action::Mode(i)),
            Some(s.mode == i),
        );
        if let Some((_, q)) = l.canvas.layers.last_mut() {
            q.seed = n as u32 + 3;
            q.radius = crate::theme::theme(l.canvas.kind, l.canvas.dark).small + 1.;
        }
        text(
            l,
            [90, y, 208, 44],
            mode_name(s, i),
            14.,
            if s.mode == i { 500 } else { 400 },
            TextAlignment::Left,
            false,
        );
        if s.mode == i {
            material_row::icon(l, [304, y + 14, 16, 16], "check");
        }
        hit(
            l,
            [82, y, 250, 44],
            mode_name(s, i),
            Msg::Event(Action::Mode(i)),
        );
        y += 45;
    }
    row_line::draw(l, [42, y + 4, 284, 4], 6);
    y += 9;
    if !s.version.is_empty() {
        text(
            l,
            [40, y, 288, 38],
            &if s.english {
                format!("Version {} is here", s.version)
            } else {
                format!("Có bản {}", s.version)
            },
            14.,
            600,
            TextAlignment::Left,
            false,
        );
        text(
            l,
            [40, y + 35, 88, 24],
            &s.version_size,
            12.,
            400,
            TextAlignment::Left,
            true,
        );
        if !s.version_notes.is_empty() {
            text(
                l,
                [128, y + 35, 140, 24],
                tr(s, "Có gì mới", "What is new"),
                12.,
                400,
                TextAlignment::Left,
                true,
            );
        }
        l.button(
            [40, y + 62, 142, 36],
            tr(s, "Cập nhật", "Update"),
            Msg::Event(Action::UpdateNow),
            Some(true),
        );
        l.button(
            [186, y + 62, 142, 36],
            tr(s, "Để sau", "Later"),
            Msg::Event(Action::UpdateLater),
            Some(false),
        );
        y += 120;
    }
    material_row::draw(
        l,
        [24, y, 320, 44],
        tr(s, "Chuyển mã", "Convert text"),
        "",
        None,
        None,
        false,
        Msg::Event(Action::Convert),
        false,
    );
    material_row::draw(
        l,
        [24, y + 44, 320, 44],
        tr(s, "Mở EasyKey", "Open EasyKey"),
        &format!(
            "{}, {}",
            method(s.input_method),
            ["Unicode", "TCVN3", "VNI Windows"][s.encoding.clamp(0, 2) as usize]
        ),
        None,
        None,
        false,
        Msg::Event(Action::Open),
        false,
    );
}
