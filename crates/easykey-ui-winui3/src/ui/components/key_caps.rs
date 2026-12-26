use super::*;
pub(super) fn draw(l: &mut Layout, right: i32, y: i32, keys: &str) {
    let keys: Vec<_> = keys
        .split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    let widths: Vec<_> = keys
        .iter()
        .map(|t| match *t {
            "Ctrl" => 39,
            "Alt" => 34,
            "Shift" => 44,
            _ => 26.max(16 + font_metrics::advance(t, 11.5, 500).ceil() as i32),
        })
        .collect();
    let mut x = right - widths.iter().sum::<i32>() - 3 * (keys.len().saturating_sub(1) as i32);
    for (i, (key, w)) in keys.iter().zip(widths).enumerate() {
        layer(
            l,
            Part::Key,
            [x, y, w, 27],
            false,
            false,
            9 + i as u32,
            Some(crate::theme::theme(l.canvas.kind, l.canvas.dark).small),
        );
        text_offset(
            l,
            [x, y, w, 27],
            key,
            11.5,
            500,
            TextAlignment::Center,
            false,
            3.,
        );
        x += w + 3;
    }
}
