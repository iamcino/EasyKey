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
    if part == Part::Well && l.canvas.kind == Kind::Ink {
        return;
    }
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
    text_offset(l, r, string, size, weight, align, muted, 0.);
}
fn text_offset(
    l: &mut Layout,
    r: [i32; 4],
    string: &str,
    size: f64,
    weight: u16,
    align: TextAlignment,
    muted: bool,
    dy: f64,
) {
    let color = ink(&l.canvas, false);
    let color = if muted && l.canvas.contrast.is_none() {
        let t = crate::theme::theme(l.canvas.kind, l.canvas.dark);
        let [r, g, b] = t.ink2;
        Color::rgb(r, g, b)
    } else {
        color
    };
    text_color_offset(l, r, string, size, weight, align, color, dy);
}
fn text_color(
    l: &mut Layout,
    r: [i32; 4],
    string: &str,
    size: f64,
    weight: u16,
    align: TextAlignment,
    color: Color,
) {
    text_color_offset(l, r, string, size, weight, align, color, 0.);
}
fn text_color_offset(
    l: &mut Layout,
    r: [i32; 4],
    string: &str,
    size: f64,
    weight: u16,
    align: TextAlignment,
    color: Color,
    dy: f64,
) {
    let [x, y, w, h] = r;
    let mut margin = l.at(x, y);
    margin.top += dy * f64::from(l.canvas.text_scale);
    l.controls.push(
        Grid::new()
            .width(l.length(w))
            .height(l.length(h))
            .margin(margin)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .children(vec![TextBlock::new()
                .text(string)
                .font_family(font(weight))
                .font_size(size)
                .text_wrapping(TextWrapping::Wrap)
                .line_height(size * 1.4)
                .character_spacing(if size >= 24. {
                    -44
                } else if size == 14. && weight == 400 {
                    13
                } else {
                    0
                })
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
    let [rr, g, b] = crate::theme::theme(l.canvas.kind, l.canvas.dark).ink;
    let mut resources = clear_button_resources(Color::transparent());
    for prefix in ["ButtonBackground", "SubtleButtonBackground"] {
        resources = resources
            .set(format!("{prefix}PointerOver"), Color::argb(13, rr, g, b))
            .set(format!("{prefix}Pressed"), Color::argb(23, rr, g, b));
    }
    l.controls.push(
        Button::new()
            .style(ButtonStyle::Subtle)
            .resource_overrides(resources)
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
pub(super) mod confirm_sheet;
pub(super) mod convert_window;
mod easykey_row;
mod easykey_toggle_row;
mod font_metrics;
pub(super) mod hotkey_window;
mod list_range;
pub(super) mod list_sheet;
mod material_button;
mod material_field;
mod material_picker;
mod material_switch;
pub(super) mod scroll_chrome;
pub(super) mod settings_pages;
pub(super) mod welcome_window;

fn title(l: &mut Layout, s: &State, name: &str) {
    title_bar::draw(s, l);
    if l.split {
        l.offset = 0;
    }
    text(
        l,
        [44, 36, 360, 36],
        name,
        14.,
        600,
        TextAlignment::Left,
        false,
    );
    hit(l, [14, 36, 400, 36], name, Msg::Back);
    text_color(l, [14, 38, 22, 32], "←", 20., 500, TextAlignment::Center, ink(&l.canvas, false));
    if l.split {
        l.fixed_controls.append(&mut l.controls);
        l.offset = 72;
    }
}
fn rect(l: &mut Layout, r: [i32; 4], color: Color, radius: f64) {
    let [x, y, w, h] = r;
    l.controls.push(
        Border::new()
            .background(color)
            .corner_radius(radius)
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .into(),
    );
}
fn toggle_hit(l: &mut Layout, r: [i32; 4], label: &str, on: bool, msg: Msg) {
    let [x, y, w, h] = r;
    l.controls.push(
        ToggleButton::new()
            .min_width(0.)
            .min_height(0.)
            .padding(0.)
            .resource_overrides(clear_button_resources(Color::transparent()))
            .is_checked(on)
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .automation_name(label)
            .on_is_checked_changed(l.cx.callback(move |_: Option<bool>| msg.clone()))
            .into(),
    );
}

fn danger(l: &Layout) -> Color {
    if l.canvas.contrast.is_some() {
        ink(&l.canvas, false)
    } else {
        rgb(crate::theme::danger_text(l.canvas.dark))
    }
}
fn words(l: &Layout) -> Color {
    if l.canvas.contrast.is_some() {
        ink(&l.canvas, false)
    } else {
        rgb(crate::theme::theme(l.canvas.kind, l.canvas.dark).words)
    }
}
fn muted_ink(l: &Layout) -> Color {
    if l.canvas.contrast.is_some() {
        ink(&l.canvas, false)
    } else {
        rgb(crate::theme::theme(l.canvas.kind, l.canvas.dark).ink2)
    }
}
fn chevron(l: &mut Layout, r: [i32; 4], up: bool, color: Color) {
    thread_local! { static CHEVRONS: RefCell<HashMap<(bool,Color),EncodedImage>> = RefCell::new(HashMap::new()); }
    let cached = CHEVRONS.with(|c| c.borrow().get(&(up, color)).cloned());
    let data = if let Some(cached) = cached {
        cached
    } else {
        // Use the same underlying alpha mask as the kit's chevron-down asset.
        let mask = if up {
            include_bytes!("icons/chevron-up-mask.png").as_slice()
        } else {
            include_bytes!("icons/chevron-down-mask.png").as_slice()
        };
        let decoder = png::Decoder::new(std::io::Cursor::new(mask));
        let Ok(mut reader) = decoder.read_info() else {
            return;
        };
        let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let Ok(info) = reader.next_frame(&mut buf) else {
            return;
        };
        for px in buf.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
        }
        let mut encoded = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut encoded, info.width, info.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let Ok(mut writer) = enc.write_header() else {
                return;
            };
            if writer.write_image_data(&buf).is_err() {
                return;
            }
        }
        let data = EncodedImage::new(encoded);
        CHEVRONS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 128 {
                c.clear();
            }
            c.insert((up, color), data.clone());
        });
        data
    };
    let [x, y, w, h] = r;
    l.controls.push(
        Image::new()
            .source_data(data)
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .into(),
    );
}

fn ground_ink(l: &Layout) -> Color {
    if l.canvas.clear && !l.canvas.tray && l.canvas.kind == Kind::Glass {
        ink(&l.canvas, false)
    } else {
        muted_ink(l)
    }
}
