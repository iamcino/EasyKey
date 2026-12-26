use super::*;
pub(in crate::ui) fn draw(s: &State, choice: Option<&'static str>, l: &mut Layout) {
    layer(
        l,
        Part::Scene,
        [0, 424, 440, 104],
        s.mode == 1,
        s.mode == 2,
        1,
        Some(0.),
    );
    title_bar::draw(s, l);
    let h = mode_card::draw(s, l, 40);
    let y = 40 + h + 14;
    card::draw(
        l,
        [24, y, 392, 271 + if choice.is_some() { 116 } else { 0 }],
    );
    let mut row = y + 3;
    material_row::draw(
        l,
        [24, row, 392, 44],
        tr(s, "Chuyển bằng phím", "Switch keys"),
        "",
        Some("keyboard"),
        Some(&s.switch_keys),
        false,
        Msg::Event(Action::SwitchKeys),
        true,
    );
    row += 44;
    choice_row::draw(
        l,
        [24, row, 392, 44],
        tr(s, "Kiểu gõ", "Input method"),
        "edit",
        "input_method",
        &["Telex", "VNI", "Simple Telex"],
        s.input_method,
        choice == Some("input_method"),
        true,
    );
    row += 44
        + if choice == Some("input_method") {
            116
        } else {
            0
        };
    choice_row::draw(
        l,
        [24, row, 392, 44],
        tr(s, "Bảng mã", "Encoding"),
        "letters",
        "encoding",
        &["Unicode", "TCVN3", "VNI Windows"],
        s.encoding,
        choice == Some("encoding"),
        true,
    );
    row += 44 + if choice == Some("encoding") { 116 } else { 0 };
    let count = if s.shortcut_count.is_empty() {
        format!("{} {}", s.pairs.len(), tr(s, "mục", "items"))
    } else {
        s.shortcut_count.clone()
    };
    material_row::draw(
        l,
        [24, row, 392, 44],
        tr(s, "Gõ tắt", "Shortcuts"),
        &count,
        Some("bolt"),
        None,
        false,
        Msg::Page(Page::Shortcuts),
        true,
    );
    material_row::draw(
        l,
        [24, row + 44, 392, 44],
        tr(s, "Chuyển mã", "Convert text"),
        "",
        Some("convert"),
        None,
        false,
        Msg::Event(Action::Convert),
        true,
    );
    material_row::draw(
        l,
        [24, row + 88, 392, 44],
        tr(s, "Cài đặt", "Settings"),
        "",
        Some("settings"),
        None,
        false,
        Msg::Page(Page::Settings),
        false,
    );
}
