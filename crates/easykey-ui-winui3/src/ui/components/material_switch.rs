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
    let knob_radius = match l.canvas.kind {
        Kind::Paper => 2.,
        Kind::Christmas => 7.,
        Kind::Tet => 4.,
        _ => side as f32 / 2.,
    };
    if l.canvas.kind != Kind::Ink {
        layer(
            l,
            Part::Key,
            [sx, y + 4, side, side],
            false,
            false,
            7,
            Some(knob_radius),
        );
    }
    let bare = !l.canvas.dark && !matches!(l.canvas.kind, Kind::Glass | Kind::Ink);
    let inset = if l.canvas.kind == Kind::Ink { 0. } else { 1.5 };
    let alpha = if bare { 0.86 * (1. - at) } else { 1. };
    let mix = |i: usize| {
        if bare {
            t.ink2[i]
        } else {
            (t.ink2[i] as f32 * (1. - at) + t.on_fill[i] as f32 * at).round() as u8
        }
    };
    let dimension = l.length(side) - 2. * inset * f64::from(l.canvas.text_scale);
    let mut margin = l.at(sx, y + 4);
    margin.left += inset * f64::from(l.canvas.text_scale);
    margin.top += inset * f64::from(l.canvas.text_scale);
    let overlay_radius = if l.canvas.kind == Kind::Paper {
        1.
    } else {
        (knob_radius - inset as f32).max(0.)
    };
    l.controls.push(
        Border::new()
            .width(dimension)
            .height(dimension)
            .background(Color::argb(
                (alpha * 255.).round() as u8,
                mix(0),
                mix(1),
                mix(2),
            ))
            .corner_radius(f64::from(overlay_radius))
            .margin(margin)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .into(),
    );
}
pub(super) fn draw(l: &mut Layout, r: [i32; 4], label: &str, on: bool, msg: Msg) {
    face(l, r, on);
    toggle_hit(l, r, label, on, msg);
}
