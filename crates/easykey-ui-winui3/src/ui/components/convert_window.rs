use super::*;
#[derive(Default)]
pub(in crate::ui) struct ConvertModel {
    pub(in crate::ui) source: String,
    pub(in crate::ui) result: String,
    pub(in crate::ui) from: i32,
    pub(in crate::ui) to: i32,
    pub(in crate::ui) letter_case: i32,
    pub(in crate::ui) strip: bool,
    pub(in crate::ui) found: i32,
    pub(in crate::ui) revision: u64,
    pub(in crate::ui) copied: bool,
}
impl ConvertModel {
    pub(in crate::ui) fn swap(&mut self) {
        let from = if self.from > 0 {
            self.from - 1
        } else {
            self.found.max(0)
        };
        self.from = if self.to == 3 { 1 } else { self.to + 1 };
        self.to = from;
        if !self.result.is_empty() {
            self.source = self.result.clone();
        }
    }
}
fn picker(l: &mut Layout, r: [i32; 4], labels: &[&str], selected: i32, which: u8) {
    let [x, y, w, h] = r;
    layer(l, Part::Well, r, false, false, 2, None);
    let kw = (w - 14 - (labels.len() as i32 - 1) * 4) / labels.len() as i32;
    for (i, label) in labels.iter().enumerate() {
        let k = [x + 7 + i as i32 * (kw + 4), y + 6, kw, h - 13];
        l.button(
            k,
            label,
            Msg::ConvertChoice(which, i as i32),
            Some(selected == i as i32),
        );
        if let Some((_, q)) = l.canvas.layers.last_mut() {
            q.seed = i as u32 + 3;
        }
    }
}
pub(in crate::ui) fn draw(s: &State, m: &ConvertModel, l: &mut Layout) {
    let t = |a, b| tr(s, a, b);
    title_bar::draw(s, l);
    card::draw(l, [24, 52, 378, 387]);
    card::draw(l, [454, 52, 378, 387]);
    text(
        l,
        [36, 62, 160, 28],
        t("Từ", "From"),
        14.,
        600,
        TextAlignment::Left,
        false,
    );
    text(
        l,
        [466, 62, 160, 28],
        t("Sang", "To"),
        14.,
        600,
        TextAlignment::Left,
        false,
    );
    let note = match m.to {
        1 => t("Dùng phông .VnTime, .VnArial", "Use .VnTime, .VnArial"),
        2 => t("Dùng phông VNI-Times", "Use VNI-Times"),
        3 => t(
            "Unicode, dấu tách rời khỏi chữ",
            "Unicode, marks apart from letters",
        ),
        _ => "",
    };
    text(
        l,
        [525, 57, 295, 28],
        note,
        12.,
        400,
        TextAlignment::Right,
        true,
    );
    let names = ["Unicode", "TCVN3", "VNI Windows", t("Tổ hợp", "Combining")];
    if m.from == 0 && m.found >= 0 && !m.source.is_empty() {
        text(
            l,
            [180, 57, 210, 28],
            &format!(
                "{} {}",
                t("Nhận ra:", "Found:"),
                names[m.found.clamp(0, 3) as usize]
            ),
            12.,
            400,
            TextAlignment::Right,
            true,
        );
    }
    picker(
        l,
        [36, 91, 354, 45],
        &[t("Tự động", "Auto"), "Unicode", "TCVN3", "VNI"],
        m.from,
        0,
    );
    picker(
        l,
        [466, 91, 354, 45],
        &["Unicode", "TCVN3", "VNI", t("Tổ hợp", "Combining")],
        m.to,
        1,
    );
    material_field::draw_bare(
        l,
        [36, 144, 354, 241],
        t("Văn bản cần chuyển", "Text to convert"),
        t("Dán văn bản vào đây", "Paste text here"),
        &m.source,
        0,
        false,
    );
    material_field::draw_bare(
        l,
        [466, 144, 354, 241],
        t("Kết quả", "Result"),
        t("Kết quả hiện ở đây", "The result appears here"),
        &m.result,
        1,
        true,
    );
    if !m.source.is_empty() {
        l.button(
            [244, 393, 74, 36],
            t("Xoá", "Clear"),
            Msg::Paste(String::new()),
            Some(false),
        );
    }
    l.button(
        [325, 393, 65, 36],
        t("Dán", "Paste"),
        Msg::Event(Action::ClipboardPaste),
        Some(m.source.is_empty()),
    );
    l.button_enabled(
        [717, 393, 103, 36],
        if m.copied {
            t("Đã sao chép", "Copied")
        } else {
            t("Sao chép", "Copy")
        },
        Msg::Event(Action::ClipboardCopy(m.result.clone())),
        Some(!m.result.is_empty()),
        !m.result.is_empty(),
    );
    let theme = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let [r, g, b] = theme.ink;
    rect(
        l,
        [410, 229, 36, 36],
        Color::argb(if l.canvas.dark { 23 } else { 14 }, r, g, b),
        f64::from(theme.small + 2.),
    );
    material_row::icon(l, [418, 237, 20, 20], "convert-swap");
    hit(
        l,
        [410, 229, 36, 36],
        t("Đảo chiều", "Swap"),
        Msg::ConvertSwap,
    );
    text(
        l,
        [24, 455, 73, 41],
        t("Kiểu chữ", "Letters"),
        14.,
        500,
        TextAlignment::Left,
        false,
    );
    picker(
        l,
        [97, 453, 560, 41],
        &[
            t("Giữ nguyên", "As they are"),
            t("CHỮ HOA", "CAPITALS"),
            t("chữ thường", "small"),
            t("Hoa Đầu Từ", "Each Word"),
            t("Hoa đầu câu", "Sentence"),
        ],
        m.letter_case,
        2,
    );
    text(
        l,
        [670, 455, 107, 41],
        t("Bỏ dấu", "Remove marks"),
        14.,
        500,
        TextAlignment::Right,
        false,
    );
    material_switch::draw(
        l,
        [790, 461, 46, 26],
        t("Bỏ dấu", "Remove marks"),
        m.strip,
        Msg::ConvertChoice(3, i32::from(!m.strip)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swap_uses_detected_encoding_and_combining_as_unicode() {
        let mut m = ConvertModel {
            source: "a".into(),
            result: "b".into(),
            from: 0,
            to: 3,
            found: 2,
            ..Default::default()
        };
        m.swap();
        assert_eq!((m.from, m.to), (1, 2));
        assert_eq!(m.source, "b");
    }
}
