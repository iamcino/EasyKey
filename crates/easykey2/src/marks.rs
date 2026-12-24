//! The marks of EasyKey at any size. The software renderer does not smooth a
//! picture that it shrinks, so they are brought to size here. The installer
//! has this file too.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashMap;

/// Which mark (its place in the list), on a tile or not, and its side in pixels.
pub type MarkKey = (usize, bool, u32);

/// `mark` is the picture that `key` names, as it is stored.
pub fn mark_at(key: MarkKey, mark: &Image) -> Image {
    thread_local!(static MADE: RefCell<HashMap<MarkKey, Image>> = RefCell::default());
    if let Some(made) = MADE.with_borrow(|made| made.get(&key).cloned()) {
        return made;
    }
    let made = match mark.to_rgba8() {
        Some(pixels) if (1..pixels.width()).contains(&key.2) => {
            Image::from_rgba8(smaller(&pixels, key.2))
        }
        _ => mark.clone(),
    };
    MADE.with_borrow_mut(|all| all.insert(key, made.clone()));
    made
}

/// The square picture at `side` pixels: each pixel is the mean of what it
/// covers, and clear ones have no say in the colour.
fn smaller(from: &SharedPixelBuffer<Rgba8Pixel>, side: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (width, pixels) = (from.width() as usize, from.as_slice());
    let step = from.width() as f32 / side as f32;
    // The part of source pixel `at` that lies in target pixel `to`.
    let share = |to: usize, at: usize| {
        let (start, end) = (to as f32 * step, (to + 1) as f32 * step);
        (end.min(at as f32 + 1.0) - start.max(at as f32)).max(0.0)
    };
    let range = |to: usize| {
        let start = (to as f32 * step) as usize;
        start..(((to + 1) as f32 * step).ceil() as usize).min(width)
    };
    let mut out = SharedPixelBuffer::new(side, side);
    for (index, pixel) in out.make_mut_slice().iter_mut().enumerate() {
        let (column, row) = (index % side as usize, index / side as usize);
        let mut sum = [0f32; 4];
        for y in range(row) {
            for x in range(column) {
                let p = pixels[y * width + x];
                let alpha = f32::from(p.a) * share(column, x) * share(row, y);
                for (sum, value) in sum.iter_mut().zip([p.r, p.g, p.b]) {
                    *sum += f32::from(value) * alpha;
                }
                sum[3] += alpha;
            }
        }
        if sum[3] > 0.0 {
            let [r, g, b] = [sum[0], sum[1], sum[2]].map(|v| (v / sum[3]).round() as u8);
            let a = (sum[3] / (step * step)).round().min(255.0) as u8;
            *pixel = Rgba8Pixel { r, g, b, a };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_mark_keeps_its_colours_and_its_weight() {
        let mut from = SharedPixelBuffer::<Rgba8Pixel>::new(9, 9);
        for (index, pixel) in from.make_mut_slice().iter_mut().enumerate() {
            // The left part is red, the rest clear.
            let a = if index % 9 < 3 { 255 } else { 0 };
            *pixel = Rgba8Pixel {
                r: 200,
                g: a / 255,
                b: 0,
                a,
            };
        }
        let to = smaller(&from, 2);
        let [left, right] = [to.as_slice()[0], to.as_slice()[1]];
        assert_eq!((left.r, left.a), (200, 170));
        assert_eq!(right.a, 0);
    }
}
