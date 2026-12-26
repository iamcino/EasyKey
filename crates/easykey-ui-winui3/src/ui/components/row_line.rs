use super::*;
use cino_ui::draw::{material, Pixels};
thread_local! {
    static CACHE: RefCell<HashMap<(Kind,bool,u32,u32,u32),EncodedImage>> = RefCell::new(HashMap::new());
}
pub(super) fn draw(l: &mut Layout, r: [i32; 4], seed: u32) {
    let [x, y, w, h] = r;
    if l.canvas.contrast.is_some() {
        return;
    }
    let scale = l.canvas.scale;
    let width = l.length(w) as u32;
    let key = (l.canvas.kind, l.canvas.dark, width, scale.to_bits(), seed);
    let data = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(data) = cache.get(&key) {
            return Some(data.clone());
        }
        let p: Pixels = material::rule(key.0, width as f32, key.1, seed, scale);
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, p.width, p.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .ok()?
                .write_image_data(p.data.as_flattened())
                .ok()?;
        }
        // Cap the number of cached separator sizes (including DPI changes).
        if cache.len() > 128 {
            cache.clear();
        }
        let data = EncodedImage::new(bytes);
        cache.insert(key, data.clone());
        Some(data)
    });
    if let Some(data) = data {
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
}
