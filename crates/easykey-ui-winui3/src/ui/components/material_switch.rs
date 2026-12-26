use super::*;
pub(super) fn face(l: &mut Layout, r: [i32; 4], on: bool) {
    let [x, y, w, h] = r;
    let t = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let radius = match l.canvas.kind {
        Kind::Paper => 4.,
        Kind::Christmas => 9.,
        Kind::Tet => 6.,
        _ => h as f32 / 2.,
    };
    let progress = l
        .pulse
        .filter(|(rect, _, _)| *rect == r)
        .map(|(_, _, age)| (age / 160.).clamp(0., 1.))
        .unwrap_or(1.);
    let at = if on { progress } else { 1. - progress };
    if at > 0. {
        layer(l, Part::Key, r, true, false, 5, Some(radius));
        if let Some((_, shape)) = l.canvas.layers.last_mut() {
            shape.on = at;
        }
    }
    if at < 1. {
        let [r, g, b] = t.ink2;
        l.controls.push(
            Border::new()
                .width(l.length(w))
                .height(l.length(h))
                .corner_radius(radius as f64)
                .border_thickness(1.5)
                .border_brush(Color::argb(((1. - at) * 255.) as u8, r, g, b))
                .margin(l.at(x, y))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .is_hit_test_visible(false)
                .into(),
        );
    }
    let side = h - 8;
    let sx = x + 4 + ((w - side - 8) as f32 * at).round() as i32;
    if l.canvas.kind != Kind::Ink {
        layer(
            l,
            Part::Key,
            [sx, y + 4, side, side],
            false,
            false,
            7,
            Some(side as f32 / 2.),
        );
    }
    let [rr, g, b] = if on { t.on_fill } else { t.ink2 };
    rect(
        l,
        [sx + 1, y + 5, side - 2, side - 2],
        Color::rgb(rr, g, b),
        (side - 2) as f64 / 2.,
    );
}
pub(super) fn draw(l: &mut Layout, r: [i32; 4], label: &str, on: bool, msg: Msg) {
    face(l, r, on);
    toggle_hit(l, r, label, on, msg);
}
