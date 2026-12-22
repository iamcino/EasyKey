//! The short notice after the switch keys: a small pill that says "Tiếng
//! Việt" or "Tiếng Anh". This is its picture; `notice_win` shows it.

use crate::settings::{InputMethod, Mode, Settings, UiLanguage};

/// The words for the mode in use.
pub fn mode_text(settings: &Settings) -> &'static str {
    let vi = !matches!(settings.ui_language, UiLanguage::English);
    match (settings.mode, vi) {
        (Mode::Vietnamese, true) => "Tiếng Việt",
        (Mode::Vietnamese, false) => "Vietnamese",
        (Mode::Mixed, true) => "Anh-Việt",
        (Mode::Mixed, false) => "Mixed",
        (Mode::English, true) => "Tiếng Anh",
        (Mode::English, false) => "English",
    }
}

pub fn method_text(settings: &Settings) -> &'static str {
    match settings.input_method {
        InputMethod::Telex => "Telex",
        InputMethod::Vni => "VNI",
        InputMethod::SimpleTelex => "Simple Telex",
    }
}

/// Draw the pill as premultiplied BGRA, the form a layered window takes.
/// `ink` is how much text covers each pixel, `width * height` values.
pub fn draw_pill(width: usize, height: usize, ink: &[u8], dark: bool) -> Vec<u8> {
    let (paper, text): ([u8; 3], [u8; 3]) = if dark {
        ([0x2B, 0x2B, 0x2B], [0xFF, 0xFF, 0xFF])
    } else {
        ([0xFF, 0xFF, 0xFF], [0x1A, 0x1A, 0x1A])
    };
    let edge = if dark { 80.0 } else { 208.0 };
    let radius = height as f32 / 2.0;
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            // Distance from the line through the middle of the two round ends.
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let dx = px - px.clamp(radius, (width as f32 - radius).max(radius));
            let from_edge = radius - (dx * dx + (py - radius).powi(2)).sqrt();
            let cover = (from_edge + 0.5).clamp(0.0, 1.0);
            let line = (1.5 - from_edge).clamp(0.0, 1.0);
            let ink = f32::from(ink.get(y * width + x).copied().unwrap_or(0)) / 255.0;
            for channel in 0..3 {
                let base = f32::from(paper[channel]) * (1.0 - line) + edge * line;
                let mixed = base * (1.0 - ink) + f32::from(text[channel]) * ink;
                out.push((mixed * cover).round() as u8);
            }
            out.push((255.0 * cover).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pill_has_clear_corners_and_solid_text() {
        let (width, height) = (60, 20);
        let mut ink = vec![0; width * height];
        ink[10 * width + 30] = 255;
        let picture = draw_pill(width, height, &ink, false);
        let at = |x: usize, y: usize| &picture[(y * width + x) * 4..][..4];
        assert_eq!(picture.len(), width * height * 4);
        assert_eq!(at(0, 0), [0, 0, 0, 0]);
        assert_eq!(at(width - 1, height - 1), [0, 0, 0, 0]);
        assert_eq!(at(20, 10), [255, 255, 255, 255]);
        assert_eq!(at(30, 10), [0x1A, 0x1A, 0x1A, 255]);
        // Premultiplied: no colour is above its alpha.
        assert!(picture.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
    }
}
