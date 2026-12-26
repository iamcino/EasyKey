// Phase 2: source-derived main window and tray components.
use super::*;
mod card;
mod choice_row;
pub(super) mod home;
mod icon_assets;
mod key_caps;
mod material_row;
mod mode_card;
mod row_line;
pub(super) mod title_bar;
pub(super) mod tray_panel;

pub(super) fn font(weight: u16) -> &'static str {
    match weight {
        500 => "fonts/BeVietnamPro-Medium.ttf#Be Vietnam Pro Medium",
        600 => "fonts/BeVietnamPro-SemiBold.ttf#Be Vietnam Pro SemiBold",
        700 => "fonts/BeVietnamPro-Bold.ttf#Be Vietnam Pro",
        _ => "fonts/BeVietnamPro-Regular.ttf#Be Vietnam Pro",
    }
}
fn tr(s: &State, vi: &'static str, en: &'static str) -> &'static str {
    if s.english {
        en
    } else {
        vi
    }
}
fn mode_name(s: &State, i: i32) -> &'static str {
    match i {
        0 => tr(s, "Tiếng Việt", "Vietnamese"),
        1 => tr(s, "Anh-Việt", "Mixed"),
        _ => tr(s, "Tiếng Anh", "English"),
    }
}
fn modes(s: &State) -> Vec<i32> {
    if s.two_modes {
        vec![0, 2]
    } else {
        vec![0, 1, 2]
    }
}
fn layer(
    l: &mut Layout,
    part: Part,
    r: [i32; 4],
    on: bool,
    press: bool,
    seed: u32,
    radius: Option<f32>,
) {
    l.canvas.layer(part, r, on, press);
    if let Some((_, q)) = l.canvas.layers.last_mut() {
        q.seed = seed;
        if let Some(radius) = radius {
            q.radius = radius;
        }
    }
}
fn text(
    l: &mut Layout,
    r: [i32; 4],
    string: &str,
    size: f64,
    weight: u16,
    align: TextAlignment,
    muted: bool,
) {
    let [x, y, w, h] = r;
    let color = ink(&l.canvas, false);
    let color = if muted && l.canvas.contrast.is_none() {
        let t = crate::theme::theme(l.canvas.kind, l.canvas.dark);
        let [r, g, b] = t.ink2;
        Color::rgb(r, g, b)
    } else {
        color
    };
    l.controls.push(
        Grid::new()
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .children(vec![TextBlock::new()
                .text(string)
                .font_family(font(weight))
                .font_size(size)
                .font_weight(FontWeight::new(weight).unwrap())
                .foreground(color)
                .text_alignment(align)
                .vertical_alignment(VerticalAlignment::Center)
                .into()])
            .into(),
    );
}
fn hit(l: &mut Layout, r: [i32; 4], label: &str, msg: Msg) {
    let [x, y, w, h] = r;
    l.controls.push(
        Button::new()
            .style(ButtonStyle::Subtle)
            .resource_overrides(clear_button_resources(Color::transparent()))
            .background(Color::transparent())
            .padding(0.)
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .automation_name(label)
            .on_click(l.cx.message(msg))
            .into(),
    );
}
fn image(l: &mut Layout, r: [i32; 4], bytes: &'static [u8]) {
    let [x, y, w, h] = r;
    l.controls.push(
        Image::new()
            .source_data(EncodedImage::new(bytes.to_vec()))
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .into(),
    );
}
