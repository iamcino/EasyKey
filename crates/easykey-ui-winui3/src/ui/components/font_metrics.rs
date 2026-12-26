// Layout uses the same Be Vietnam Pro font files instead of guessing how
// many characters fit. DirectWrite still performs actual native shaping.
use ttf_parser::Face;
fn face(weight: u16) -> Face<'static> {
    let bytes = match weight {
        500 => include_bytes!("../../../fonts/BeVietnamPro-Medium.ttf").as_slice(),
        600 => include_bytes!("../../../fonts/BeVietnamPro-SemiBold.ttf").as_slice(),
        700 => include_bytes!("../../../fonts/BeVietnamPro-Bold.ttf").as_slice(),
        _ => include_bytes!("../../../fonts/BeVietnamPro-Regular.ttf").as_slice(),
    };
    Face::parse(bytes, 0).expect("bundled font")
}
pub(super) fn advance(text: &str, size: f32, weight: u16) -> f32 {
    let face = face(weight);
    let units = text
        .chars()
        .map(|ch| {
            face.glyph_index(ch)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(face.units_per_em() / 2) as u32
        })
        .sum::<u32>();
    units as f32 * size / face.units_per_em() as f32
}
pub(super) fn wrap_lines(text: &str, size: f32, weight: u16, width: f32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let width = width.max(size);
    let space = advance(" ", size, weight);
    text.split('\n')
        .map(|line| {
            let mut lines = 1;
            let mut used = 0.;
            for word in line.split_whitespace() {
                let len = advance(word, size, weight);
                if used > 0. && used + space + len > width {
                    lines += 1;
                    used = 0.;
                }
                if len > width {
                    let extra = (len / width).ceil() as i32 - 1;
                    lines += extra;
                    used = len - extra as f32 * width;
                } else {
                    used += if used > 0. { space + len } else { len };
                }
            }
            lines
        })
        .sum()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_face_metrics() {
        assert!((advance("Chuyển bằng phím", 14., 400) - 127.036).abs() < 0.05);
        assert!((advance("Tiếng Việt", 27., 500) - 136.215).abs() < 0.05);
        assert_eq!(wrap_lines("Tiếng Việt", 14., 400, 174.), 1);
        assert!(wrap_lines("Windows Terminal chạy quyền Admin", 12., 400, 174.) >= 2);
    }
}
