use super::*;
pub(in crate::ui) fn draw(s: &State, l: &mut Layout, first: bool) {
    let t = |a, b| tr(s, a, b);
    let (heading, body, yes, no, act, cancel) = match s.page {
        Page::ConfirmReset => (
            t("Đặt lại mọi cài đặt?", "Reset all settings?"),
            t("Bảng gõ tắt vẫn được giữ.", "Your shortcut list is kept."),
            t("Đặt lại", "Reset"),
            t("Huỷ", "Cancel"),
            Msg::Event(Action::Command("reset_settings")),
            Msg::Page(Page::System),
        ),
        Page::ConfirmShortcutFile => (
            t("Thêm vào hay thay toàn bộ?", "Add or replace?"),
            s.value("shortcut_file_question"),
            t("Thay toàn bộ", "Replace all"),
            t("Thêm vào", "Add"),
            Msg::Event(Action::ShortcutFileAnswer(true)),
            Msg::Event(Action::ShortcutFileAnswer(false)),
        ),
        _ => {
            let undo = s.flag("legacy_imported");
            let same = s.flag("legacy_same");
            let preview = s.value("legacy_preview");
            let heading = if undo {
                t("Bỏ phần đã mang sang?", "Undo the import?")
            } else if same {
                t("Hai bên đã giống nhau", "Both are already the same")
            } else if preview.is_empty() {
                t(
                    "Không đọc được cài đặt cũ",
                    "Your old settings cannot be read",
                )
            } else {
                t(
                    "Mang cài đặt từ EasyKey Legacy?",
                    "Import from EasyKey Legacy?",
                )
            };
            let body = if undo {
                t(
                    "Cài đặt về như trước. Những gì bạn sửa sau đó vẫn giữ.",
                    "Your settings go back. What you changed since then stays.",
                )
            } else if same {
                t("Không có gì để mang sang.", "There is nothing to import.")
            } else if preview.is_empty() {
                t(
                    "Mở EasyKey Legacy bản mới nhất một lần rồi thử lại.",
                    "Open the latest EasyKey Legacy once, then try again.",
                )
            } else {
                preview
            };
            let label = if undo {
                t("Hoàn tác", "Undo")
            } else if same || preview.is_empty() {
                "OK"
            } else {
                t("Mang sang", "Import")
            };
            (
                heading,
                body,
                label,
                t("Huỷ", "Cancel"),
                if undo || !preview.is_empty() && !same {
                    Msg::Event(Action::LegacyImport(undo))
                } else {
                    Msg::Page(Page::System)
                },
                Msg::Page(Page::System),
            )
        }
    };

    let heading_h = 25 * font_metrics::wrap_lines(heading, 18., 600, 352.).max(1);
    let body_h = 20 * font_metrics::wrap_lines(body, 14., 400, 352.);
    let h = 46 + heading_h + if body_h > 0 { 10 + body_h } else { 0 } + 16 + 36;
    let y = (528 - h) / 2;
    let theme = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let [r, g, b] = theme.ink;
    let radius = if l.canvas.kind == Kind::Ink {
        14.
    } else {
        f64::from(theme.radii[0])
    };
    let sheet = match (l.canvas.kind, l.canvas.dark) {
        (Kind::Porcelain, false) => [251, 252, 254],
        (Kind::Porcelain, true) => [25, 33, 59],
        (Kind::Glass, false) => [250, 251, 255],
        (Kind::Glass, true) => [24, 29, 60],
        (Kind::Paper, false) => [251, 244, 232],
        (Kind::Paper, true) => [55, 30, 16],
        (Kind::Ink, false) => [248, 248, 246],
        (Kind::Ink, true) => [27, 27, 35],
        (Kind::Christmas, false) => [252, 250, 245],
        (Kind::Christmas, true) => [25, 49, 43],
        (Kind::Tet, false) => [251, 241, 223],
        (Kind::Tet, true) => [58, 19, 12],
        (Kind::Cinder, false) => [252, 250, 247],
        (Kind::Cinder, true) => [30, 26, 25],
    };
    let backdrop = if l.canvas.contrast.is_some() {
        Color::transparent()
    } else {
        Color::argb(128, 0, 0, 0)
    };
    // Hit-testable scrim blocks clicks on the parent content.
    l.controls.push(
        Border::new()
            .background(backdrop)
            .width(l.length(440))
            .height(l.length(528))
            .into(),
    );
    shadow(l, y, h, radius);
    l.controls.push(
        Border::new()
            .background(rgb(l.canvas.contrast.map_or(sheet, |p| p[0])))
            .border_brush(Color::argb(31, r, g, b))
            .border_thickness(1.)
            .corner_radius(radius)
            .width(l.length(392))
            .height(l.length(h))
            .margin(l.at(24, y))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .into(),
    );
    text(
        l,
        [44, y + 22, 352, heading_h],
        heading,
        18.,
        600,
        TextAlignment::Left,
        false,
    );
    if body_h > 0 {
        text_color(
            l,
            [44, y + 34 + heading_h, 352, body_h],
            body,
            14.,
            400,
            TextAlignment::Left,
            muted_ink(l),
        );
    }
    let w1 = (font_metrics::advance(yes, 14., 500).ceil() as i32 + 36).max(60) + 4;
    let w2 = (font_metrics::advance(no, 14., 500).ceil() as i32 + 36).max(60);
    let refs = l.refs.borrow().confirm.clone();
    for (i, (label, msg, x, w)) in [
        (yes, act, 396 - w2 - 8 - w1, w1),
        (no, cancel, 396 - w2, w2),
    ]
    .into_iter()
    .enumerate()
    {
        let primary = first == (i == 0);
        let color = if primary {
            rgb(theme.on_fill)
        } else {
            ink(&l.canvas, false)
        };
        let bg = if l.canvas.contrast.is_some() {
            if primary {
                rgb(theme.fill)
            } else {
                Color::argb(18, r, g, b)
            }
        } else {
            Color::transparent()
        };
        face(l, [x, y + h - 56, w, 36], primary);
        let other = refs[1 - i].clone();
        let sender = l.cx.sender();
        let button = Button::new()
            .element_ref(&refs[i])
            .width(l.length(w))
            .height(l.length(36))
            .background(bg)
            .resource_overrides(clear_button_resources(bg))
            .content(
                Border::new().translation(0., 2.).content(TextBlock::new()
                    .text(label)
                    .font_family(font(500))
                    .font_weight(FontWeight::MEDIUM)
                    .font_size(14.)
                    .foreground(color)),
            )
            .automation_name(label)
            .on_click(l.cx.message(msg));
        l.controls.push(
            Border::new()
                .width(l.length(w))
                .height(l.length(36))
                .margin(l.at(x, y + h - 56))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .content(button)
                .on_got_focus(l.cx.callback(move |_: FocusEventInfo| Msg::ConfirmFocus(i == 0)))
                .on_preview_key_down(RoutedCallback::new(move |k: KeyEventInfo| {
                    if k.key == VirtualKey::TAB {
                        let _ = other.request_focus();
                        true
                    } else if k.key == VirtualKey::ESCAPE {
                        let _ = sender.send(Msg::Back);
                        true
                    } else {
                        false
                    }
                }))
                .into(),
        );
    }
}

fn face(l: &mut Layout, [x, y, w, h]: [i32; 4], primary: bool) {
    if l.canvas.contrast.is_some() {
        return;
    }
    use cino_ui::draw::material::{self, Surface, PAD};
    thread_local! {static CACHE: RefCell<HashMap<(Kind,bool,i32,i32,u32,bool),EncodedImage>>=RefCell::new(HashMap::new());}
    let theme = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let width = l.length(w) as i32;
    let height = l.length(h) as i32;
    let key = (
        l.canvas.kind,
        l.canvas.dark,
        width,
        height,
        l.canvas.scale.to_bits(),
        primary,
    );
    let data = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(value) = cache.get(&key) {
            return Some(value.clone());
        }
        let pixels: cino_ui::draw::Pixels = material::surface(
            &Surface {
                kind: key.0,
                part: Part::Key,
                width: width as f32,
                height: height as f32,
                radius: theme.small + 2.,
                dark: key.1,
                accent: theme.fill,
                on: primary as u8 as f32,
                press: 0.,
                glow: 0.,
                touch: (width as f32 / 2., height as f32 / 2.),
                seed: 21,
            },
            l.canvas.scale,
        );
        let mut buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut buf, pixels.width, pixels.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .ok()?
                .write_image_data(pixels.data.as_flattened())
                .ok()?;
        }
        let image = EncodedImage::new(buf);
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(key, image.clone());
        Some(image)
    });
    if let Some(data) = data {
        let mut margin = l.at(x, y);
        margin.left -= f64::from(PAD);
        margin.top -= f64::from(PAD);
        l.controls.push(
            Image::new()
                .source_data(data)
                .width(f64::from(width) + 2. * f64::from(PAD))
                .height(f64::from(height) + 2. * f64::from(PAD))
                .margin(margin)
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .is_hit_test_visible(false)
                .into(),
        );
    }
}

// Theme.shadow = #00000040; blur 24 DIP, offset +8 DIP. A cached alpha
// texture sits above the scrim but below the actual sheet, like Slint's shadow.
// High contrast deliberately has no shadow. Three box passes approximate the
// Gaussian at the actual device scale without a native theme-dependent shadow.
fn shadow(l: &mut Layout, y: i32, h: i32, radius: f64) {
    if l.canvas.contrast.is_some() {
        return;
    }
    const PAD: i32 = 36;
    const OFFSET: i32 = 8;
    let w = l.length(392).round() as i32;
    let height = l.length(h).round() as i32;
    let scale = l.canvas.scale.max(1.);
    let pad = (PAD as f32 * scale).ceil() as usize;
    let inner_w = (w as f32 * scale).round() as usize;
    let inner_h = (height as f32 * scale).round() as usize;
    let pw = inner_w + 2 * pad;
    let ph = inner_h + 2 * pad;
    thread_local! {static SHADOWS: RefCell<HashMap<(usize,usize,u32,u64),EncodedImage>>=RefCell::new(HashMap::new());}
    let key = (inner_w, inner_h, scale.to_bits(), radius.to_bits());
    let data = SHADOWS.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(data) = cache.get(&key) {
            return Some(data.clone());
        }
        let radius = radius as f32 * scale;
        let mut alpha = vec![0_f32; pw * ph];
        for (i, a) in alpha.iter_mut().enumerate() {
            let x = (i % pw) as f32 + 0.5 - pad as f32;
            let y = (i / pw) as f32 + 0.5 - pad as f32;
            let qx = (x - inner_w as f32 / 2.).abs() - (inner_w as f32 / 2. - radius);
            let qy = (y - inner_h as f32 / 2.).abs() - (inner_h as f32 / 2. - radius);
            let d = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius;
            *a = (0.5 - d).clamp(0., 1.);
        }
        let r = (11.5 * scale).round() as usize;
        let mut tmp = vec![0.; pw * ph];
        // Each pass uses a moving sum with transparent samples outside the mask.
        for _ in 0..3 {
            for y in 0..ph {
                let row = y * pw;
                let mut sum: f32 = alpha[row..row + (r + 1).min(pw)].iter().sum();
                for x in 0..pw {
                    tmp[row + x] = sum / (2 * r + 1) as f32;
                    if x >= r { sum -= alpha[row + x - r]; }
                    if x + r + 1 < pw { sum += alpha[row + x + r + 1]; }
                }
            }
            for x in 0..pw {
                let mut sum: f32 = (0..(r + 1).min(ph)).map(|y| tmp[y * pw + x]).sum();
                for y in 0..ph {
                    alpha[y * pw + x] = sum / (2 * r + 1) as f32;
                    if y >= r { sum -= tmp[(y - r) * pw + x]; }
                    if y + r + 1 < ph { sum += tmp[(y + r + 1) * pw + x]; }
                }
            }
        }
        let rgba: Vec<u8> = alpha.into_iter().flat_map(|a| [0,0,0,(a.clamp(0.,1.)*64.).round() as u8]).collect();
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, pw as u32, ph as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
        }
        let data = EncodedImage::new(bytes);
        if cache.len() >= 16 { cache.clear(); }
        cache.insert(key, data.clone());
        Some(data)
    });
    if let Some(data) = data {
        let mut margin = l.at(24, y);
        let pad_dip = pad as f64 / f64::from(scale);
        margin.left -= pad_dip;
        margin.top += f64::from(OFFSET) - pad_dip;
        l.controls.push(Image::new().source_data(data)
            .width(pw as f64 / f64::from(scale))
            .height(ph as f64 / f64::from(scale))
            .margin(margin)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false).into());
    }
}
