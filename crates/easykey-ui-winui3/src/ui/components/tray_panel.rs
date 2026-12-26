use super::*;
pub(in crate::ui) fn height(s: &State, choice: Option<&'static str>) -> u32 {
    (extra(s, choice)
        + 364
        + if s.note.is_empty() { 0 } else { 13 }
        + if s.version.is_empty() { 0 } else { 112 }
        - if s.two_modes { 45 } else { 0 }) as u32
}
fn extra(s: &State, choice: Option<&'static str>) -> i32 {
    if choice == Some("news") {
        s.version_notes
            .iter()
            .map(|n| font_metrics::wrap_lines(n, 12., 400, 272.) * 17 + 4)
            .sum::<i32>()
            + 6
    } else {
        0
    }
}
pub(in crate::ui) fn draw(s: &State, choice: Option<&'static str>, l: &mut Layout) {
    let note = if s.note.is_empty() { 0 } else { 12 }; // source header: 76px or 88px
    let h = 316 + note + extra(s, choice) + if s.version.is_empty() { 0 } else { 112 }
        - if s.two_modes { 45 } else { 0 };
    let framed = matches!(l.canvas.kind, Kind::Glass | Kind::Ink);
    let radius = if l.canvas.kind == Kind::Ink {
        Some(14.)
    } else {
        None
    };
    layer(
        l,
        if framed { Part::Frame } else { Part::Card },
        [24, 24, 320, h],
        false,
        false,
        7,
        radius,
    );
    l.canvas.scene_opacity = if note == 0 { 1. } else { 0.45 };
    layer(l, Part::Scene, [24, 24, 320, 75], false, false, 1, Some(0.));
    text_offset(
        l,
        [40, 44, 156, 34],
        mode_name(s, s.mode),
        24.,
        500,
        TextAlignment::Left,
        false,
        4.,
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
    let choices = modes(s);
    let index = |i| choices.iter().position(|m| *m == i).unwrap_or(0) as f32;
    let mark = if let Some((old, at)) = l.mode_slide {
        index(old) + (index(s.mode) - index(old)) * at
    } else {
        index(s.mode)
    };
    layer(
        l,
        Part::Well,
        [32, y + (45. * mark).round() as i32, 304, 44],
        false,
        false,
        8,
        None,
    );
    for (n, i) in choices.into_iter().enumerate() {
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
        text_offset(
            l,
            [90, y, 208, 44],
            mode_name(s, i),
            14.,
            if s.mode == i { 500 } else { 400 },
            TextAlignment::Left,
            false,
            if i == 0 { 2.5 } else { 0.5 },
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
            500,
            TextAlignment::Left,
            false,
        );
        text(
            l,
            [41, y + 29, 88, 24],
            &s.version_size,
            12.,
            400,
            TextAlignment::Left,
            true,
        );
        if !s.version_notes.is_empty() {
            let label = tr(s, "Có gì mới", "What is new");
            let label_x = 40 + font_metrics::advance(&s.version_size, 12., 400).ceil() as i32 + 15;
            let label_w = font_metrics::advance(label, 12., 400).ceil() as i32 + 4;
            text_color(
                l,
                [label_x, y + 29, label_w, 24],
                label,
                12.,
                400,
                TextAlignment::Left,
                words(l),
            );
            chevron(l, [label_x + label_w + 3, y + 36, 10, 10], choice == Some("news"), words(l));
            hit(
                l,
                [label_x - 4, y + 29, label_w + 23, 24],
                label,
                Msg::Choice(if choice == Some("news") {
                    None
                } else {
                    Some("news")
                }),
            );
        }
        let ex = extra(s, choice);
        if ex > 0 {
            let mut ny = y + 64;
            for note in &s.version_notes {
                let h = font_metrics::wrap_lines(note, 12., 400, 272.) * 17 + 4;
                rect(l, [40, ny + 8, 4, 4], words(l), 0.);
                text(
                    l,
                    [52, ny, 276, h],
                    note,
                    12.,
                    400,
                    TextAlignment::Left,
                    false,
                );
                ny += h;
            }
        }
        l.button(
            [120, y + 68 + ex, 84, 36],
            tr(s, "Để sau", "Later"),
            Msg::Event(Action::UpdateLater),
            Some(false),
        );
        l.button(
            [212, y + 68 + ex, 116, 36],
            tr(s, "Cập nhật", "Update"),
            Msg::Event(Action::UpdateNow),
            Some(true),
        );
        y += 112 + ex;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review8_tray_sizes() {
        let mut s = State::default();
        assert_eq!(height(&s, None), 364);
        s.note = "Note".into();
        assert_eq!(height(&s, None), 377); // logical canvas ceil; native window is 376.5 DIP
        s.note.clear();
        s.version = "2.1.0".into();
        assert_eq!(height(&s, None), 476);
        s.version.clear();
        s.two_modes = true;
        assert_eq!(height(&s, None), 319);
    }
}
