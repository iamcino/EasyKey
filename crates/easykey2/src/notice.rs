//! The short notice after the switch keys: a card with the mode in use, and
//! below it the input method and the encoding. This is its picture;
//! `notice_win` shows it.

use crate::settings::{Encoding, InputMethod, Mode, Settings};

/// The words for the mode in use.
pub fn mode_text(settings: &Settings) -> &'static str {
    let vi = !settings.in_english();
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

pub fn encoding_text(settings: &Settings) -> &'static str {
    match settings.encoding {
        Encoding::Unicode if settings.combining_marks => {
            if settings.in_english() {
                "Unicode combining"
            } else {
                "Unicode tổ hợp"
            }
        }
        Encoding::Unicode => "Unicode",
        Encoding::Tcvn3 => "TCVN3",
        Encoding::VniWindows => "VNI Windows",
    }
}

/// The letters on the tile of a mode, the same in both languages.
pub fn badge_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Vietnamese => "V",
        Mode::Mixed => "EV",
        Mode::English => "E",
    }
}

/// The second line: how the keys are read, or how to get back.
pub fn detail_text(settings: &Settings) -> String {
    let vi = !settings.in_english();
    match (settings.mode, vi) {
        (Mode::English, true) => format!("Bấm {} để gõ tiếng Việt", settings.switch_keys),
        (Mode::English, false) => format!("{} for Vietnamese", settings.switch_keys),
        _ => format!("{} · {}", method_text(settings), encoding_text(settings)),
    }
}

/// How much text covers each pixel, `width * height` values.
#[derive(Clone, Debug, Default)]
pub struct Ink {
    pub width: usize,
    pub height: usize,
    pub cover: Vec<u8>,
}

impl Ink {
    /// From a picture `times` as large each way. Windows smooths letters
    /// only from left to right at their real size; made larger and brought
    /// back, they are smooth both ways.
    pub fn from_larger(width: usize, height: usize, times: usize, larger: &[u8]) -> Self {
        let (small_width, small_height) = (width / times, height / times);
        let mut cover = Vec::with_capacity(small_width * small_height);
        for y in 0..small_height {
            for x in 0..small_width {
                let sum: usize = (0..times)
                    .flat_map(|row| {
                        let start = (y * times + row) * width + x * times;
                        &larger[start..start + times]
                    })
                    .map(|value| usize::from(*value))
                    .sum();
                cover.push((sum / (times * times)) as u8);
            }
        }
        Ink {
            width: small_width,
            height: small_height,
            cover,
        }
    }

    /// The ink at a pixel of the card when this text starts at `left`, `top`.
    fn at(&self, x: usize, y: usize, left: usize, top: usize) -> f32 {
        let (Some(x), Some(y)) = (x.checked_sub(left), y.checked_sub(top)) else {
            return 0.0;
        };
        if x >= self.width || y >= self.height {
            return 0.0;
        }
        f32::from(self.cover[y * self.width + x]) / 255.0
    }
}

pub type Rgb = [u8; 3];

/// The colours of the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub paper: Rgb,
    pub ink: Rgb,
    pub soft_ink: Rgb,
    /// Of the corners of the card and of the tile, in points.
    pub radius: f32,
    pub tile_radius: f32,
    /// The tile of a mode that types Vietnamese, and the letters on it.
    pub accent: Rgb,
    pub on_accent: Rgb,
}

pub struct Badge {
    pub ink: Ink,
    /// Filled with the accent colour: this mode types Vietnamese.
    pub accent: bool,
}

/// Font sizes, in points of 1/96 inch.
pub const TITLE_SIZE: f32 = 17.0;
pub const DETAIL_SIZE: f32 = 13.0;
pub const BADGE_SIZE: f32 = 17.0;

/// How far a rounded box covers the pixel whose middle is at `x`, `y`.
/// `bounds` is left, top, right, bottom.
fn box_cover(x: f32, y: f32, bounds: [f32; 4], radius: f32) -> f32 {
    let [left, top, right, bottom] = bounds;
    let dx = (left + radius - x).max(x - (right - radius));
    let dy = (top + radius - y).max(y - (bottom - radius));
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

/// Draw the card as premultiplied BGRA, the form a layered window takes.
/// Returns its width and height too. `scale` is 1 at 96 dpi.
pub fn draw_card(
    scale: f32,
    badge: Option<&Badge>,
    title: &Ink,
    detail: Option<&Ink>,
    look: Look,
) -> (usize, usize, Vec<u8>) {
    let px = |points: f32| (points * scale).round() as usize;
    // Room for the shadow around the card.
    let margin = px(14.0);
    let (pad, tile, gap) = (px(12.0), px(40.0), px(12.0));
    let side = if badge.is_some() { pad } else { px(18.0) };
    let text_left = margin + side + badge.map_or(0, |_| tile + gap);
    let text_width = title.width.max(detail.map_or(0, |ink| ink.width));
    let card_height = if badge.is_some() {
        tile + 2 * pad
    } else {
        px(44.0)
    };
    let width = text_left + text_width + px(20.0) + margin;
    let height = card_height + 2 * margin;
    let text_height = title.height + detail.map_or(0, |ink| ink.height);
    let title_top = (height.saturating_sub(text_height)) / 2;
    let detail_top = title_top + title.height;
    let tile_left = margin + side;
    let tile_top = (height - tile) / 2;

    let card = [margin, margin, width - margin, height - margin].map(|v| v as f32);
    let tile_box = [tile_left, tile_top, tile_left + tile, tile_top + tile].map(|v| v as f32);
    let Look { paper, ink, .. } = look;
    // A little ink on the paper.
    let tint = |by: f32| -> Rgb {
        std::array::from_fn(|c| {
            (f32::from(paper[c]) * (1.0 - by) + f32::from(ink[c]) * by).round() as u8
        })
    };
    let (edge, quiet_tile) = (tint(0.14), tint(0.09));
    let radius = look.radius * scale;
    let line = scale.max(1.0);
    let shadow = if look.dark { 0.45 } else { 0.22 };

    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cover = box_cover(cx, cy, card, radius);
            let inside = box_cover(
                cx,
                cy,
                [
                    card[0] + line,
                    card[1] + line,
                    card[2] - line,
                    card[3] - line,
                ],
                radius - line,
            );
            let mut colour = [0f32; 3];
            for channel in 0..3 {
                colour[channel] =
                    f32::from(edge[channel]) * (1.0 - inside) + f32::from(paper[channel]) * inside;
            }
            let mut lay = |over: Rgb, by: f32| {
                for channel in 0..3 {
                    colour[channel] = colour[channel] * (1.0 - by) + f32::from(over[channel]) * by;
                }
            };
            if let Some(badge) = badge {
                let (fill, letters) = if badge.accent {
                    (look.accent, look.on_accent)
                } else {
                    (quiet_tile, ink)
                };
                lay(fill, box_cover(cx, cy, tile_box, look.tile_radius * scale));
                let left = tile_left + tile.saturating_sub(badge.ink.width) / 2;
                let top = tile_top + tile.saturating_sub(badge.ink.height) / 2;
                lay(letters, badge.ink.at(x, y, left, top));
            }
            lay(ink, title.at(x, y, text_left, title_top));
            if let Some(detail) = detail {
                lay(look.soft_ink, detail.at(x, y, text_left, detail_top));
            }

            // The shadow falls a little below the card and fades to nothing
            // before the picture ends.
            let drop = 3.0 * scale;
            let reach = margin as f32 - drop;
            let dx = (card[0] + radius - cx)
                .max(cx - (card[2] - radius))
                .max(0.0);
            let dy = (card[1] + drop + radius - cy)
                .max(cy - drop - (card[3] - radius))
                .max(0.0);
            let far = ((dx.hypot(dy) - radius) / reach).clamp(0.0, 1.0);
            let shade = shadow * (1.0 - far).powi(3) * (1.0 - cover);
            for value in [colour[2], colour[1], colour[0]] {
                out.push((value * cover).round() as u8);
            }
            out.push((255.0 * (cover + shade)).round().min(255.0) as u8);
        }
    }
    (width, height, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::UiLanguage;

    fn block(width: usize, height: usize) -> Ink {
        Ink {
            width,
            height,
            cover: vec![255; width * height],
        }
    }

    #[test]
    fn the_card_has_clear_corners_smooth_edges_and_solid_text() {
        let look = Look {
            dark: false,
            paper: [0xFC; 3],
            ink: [0x1A; 3],
            soft_ink: [0x5C; 3],
            radius: 12.0,
            tile_radius: 9.0,
            accent: [0, 0x5F, 0xB8],
            on_accent: [0xFF; 3],
        };
        let badge = Badge {
            ink: block(4, 4),
            accent: true,
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (width, height, picture) = draw_card(
                scale,
                Some(&badge),
                &block(80, 20),
                Some(&block(60, 14)),
                look,
            );
            assert_eq!(picture.len(), width * height * 4);
            let at = |x: usize, y: usize| &picture[(y * width + x) * 4..][..4];
            assert_eq!(at(0, 0), [0; 4]);
            assert_eq!(at(width - 1, height - 1), [0; 4]);
            let middle = height / 2;
            let tile = ((14.0 + 12.0 + 6.0) * scale) as usize;
            assert_eq!(at(tile, middle), [0xB8, 0x5F, 0, 255]);
            // Premultiplied: no colour is above its alpha.
            assert!(picture.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
            // A round corner in steps would have no half covered pixels.
            let soft = picture
                .chunks(4)
                .filter(|p| p[0] > 40 && p[3] < 250)
                .count();
            assert!(soft > 20, "{soft}");
        }
    }

    #[test]
    fn letters_drawn_larger_come_back_smooth() {
        let larger = [255, 255, 0, 0, 255, 255, 0, 255];
        let ink = Ink::from_larger(4, 2, 2, &larger);
        assert_eq!((ink.width, ink.height), (2, 1));
        assert_eq!(ink.cover, [255, 63]);
    }

    #[test]
    fn the_second_line_names_method_and_encoding_or_the_way_back() {
        let mut settings = Settings {
            mode: Mode::Mixed,
            encoding: Encoding::Tcvn3,
            ui_language: UiLanguage::Vietnamese,
            ..Settings::default()
        };
        assert_eq!(detail_text(&settings), "Telex · TCVN3");
        settings.mode = Mode::English;
        assert_eq!(detail_text(&settings), "Bấm Alt+Z để gõ tiếng Việt");
    }
}
