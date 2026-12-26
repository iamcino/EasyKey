// Cino UI Page.fade-edges and ScrollBar. A ScrollView provides native
// keyboard/touch/wheel scrolling and position events; the kit paints the bar.
use super::*;
use std::cell::RefCell;
thread_local! {static FADE:RefCell<HashMap<([u8;3],bool),EncodedImage>>=RefCell::new(HashMap::new());}
fn fade_color(kind: Kind, dark: bool) -> [u8; 3] {
    match (kind, dark) {
        (Kind::Porcelain, false) => [234, 240, 249],
        (Kind::Porcelain, true) => [8, 12, 26],
        (Kind::Glass, false) => [247, 247, 254],
        (Kind::Glass, true) => [12, 15, 51],
        (Kind::Paper, false) => [247, 226, 200],
        (Kind::Paper, true) => [34, 16, 8],
        (Kind::Ink, false) => [247, 247, 245],
        (Kind::Ink, true) => [20, 20, 26],
        (Kind::Tet, false) => [237, 232, 223],
        (Kind::Tet, true) => [15, 8, 6],
        (Kind::Cinder, false) => [236, 232, 227],
        (Kind::Cinder, true) => [36, 33, 32],
        (_, false) => [226, 234, 230],
        (_, true) => [16, 29, 26],
    }
}
fn fade(color: [u8; 3], bottom: bool) -> Option<EncodedImage> {
    FADE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(f) = cache.get(&(color, bottom)) {
            return Some(f.clone());
        }
        let pixels: Vec<u8> = (0..28)
            .flat_map(|i| {
                [
                    color[0],
                    color[1],
                    color[2],
                    if bottom {
                        (255 * i / 27) as u8
                    } else {
                        (255 * (27 - i) / 27) as u8
                    },
                ]
            })
            .collect();
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, 1, 28);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().ok()?.write_image_data(&pixels).ok()?;
        }
        let f = EncodedImage::new(bytes);
        cache.insert((color, bottom), f.clone());
        Some(f)
    })
}
pub(in crate::ui) fn draw(
    s: &State,
    m: ScrollViewMetrics,
    hot: bool,
    pressed: bool,
    header: f64,
    width: f64,
    height: f64,
    clear: bool,
    cx: &mut ViewContext<Settings>,
    views: &mut Vec<View>,
) {
    let range = (m.extent_height - m.viewport_height).max(0.);
    if range <= 0.5 {
        return;
    }
    let kind = Kind::from_index(s.material);
    if !clear && s.contrast.is_none() {
        for (bottom, h) in [
            (false, (m.vertical_offset / 2.).clamp(0., 28.)),
            (true, ((range - m.vertical_offset) / 2.).clamp(0., 28.)),
        ] {
            if h > 0. {
                if let Some(data) = fade(fade_color(kind, s.dark), bottom) {
                    views.push(
                        Image::new()
                            .source_data(data)
                            .stretch(Stretch::Fill)
                            .width(width)
                            .height(h)
                            .margin(Thickness::new(
                                0.,
                                if bottom { height - h } else { header },
                                0.,
                                0.,
                            ))
                            .horizontal_alignment(HorizontalAlignment::Left)
                            .vertical_alignment(VerticalAlignment::Top)
                            .is_hit_test_visible(false)
                            .into(),
                    );
                }
            }
        }
    }
    let track = (m.viewport_height - 12.).max(1.);
    let thumb = (track * m.viewport_height / m.extent_height.max(1.))
        .max(32.)
        .min(track);
    let at = (track - thumb) * m.vertical_offset / range;
    let w = if hot || pressed { 8. } else { 5. };
    let [r, g, b] = crate::theme::theme(kind, s.dark).ink2;
    let color = if let Some([_, text, ..]) = s.contrast {
        rgb(text)
    } else {
        Color::argb(if pressed { 255 } else { 153 }, r, g, b)
    };
    views.push(
        Border::new()
            .background(color)
            .corner_radius(w / 2.)
            .width(w)
            .height(thumb)
            .margin(Thickness::new(
                width - 9. - w / 2.,
                header + 6. + at,
                0.,
                0.,
            ))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .is_hit_test_visible(false)
            .into(),
    );
    let send = cx.sender();
    let drag = send.clone();
    let hover = send.clone();
    views.push(
        Border::new()
            .background(Color::transparent())
            .width(10.)
            .height(track)
            .margin(Thickness::new(width - 14., header + 6., 0., 0.))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .capture_pointer_on_press(true)
            .on_pointer_entered(cx.callback(|_: PointerEventInfo| Msg::ScrollHover(true)))
            .on_pointer_exited(cx.callback(|_: PointerEventInfo| Msg::ScrollHover(false)))
            .on_pointer_pressed(RoutedCallback::new(move |e: PointerEventInfo| {
                if e.is_left_button_pressed {
                    let _ = send.send(Msg::ScrollPress(e.y));
                    true
                } else {
                    false
                }
            }))
            .on_pointer_moved(RoutedCallback::new(move |e: PointerEventInfo| {
                let _ = drag.send(Msg::ScrollMove(e.y));
                false
            }))
            .on_pointer_released(RoutedCallback::new(move |_: PointerEventInfo| {
                let _ = hover.send(Msg::ScrollEnd);
                true
            }))
            .on_pointer_canceled(cx.message(Msg::ScrollEnd))
            .into(),
    );
}
