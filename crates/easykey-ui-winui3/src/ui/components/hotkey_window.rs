use super::*;
pub(in crate::ui) struct HotkeyModel {
    pub(in crate::ui) text: String,
    pub(in crate::ui) error: String,
    held: u8,
}
impl HotkeyModel {
    pub(in crate::ui) fn new(keys: &str) -> Self {
        Self {
            text: keys.replace(" + ", "+"),
            error: String::new(),
            held: 0,
        }
    }
    fn modifier(key: VirtualKey) -> u8 {
        match key.0 {
            0x10 | 0xa0 | 0xa1 => 4,
            0x11 | 0xa2 | 0xa3 => 1,
            0x12 | 0xa4 | 0xa5 => 2,
            0x5b | 0x5c => 8,
            _ => 0,
        }
    }
    fn current(&self) -> String {
        [(1, "Ctrl"), (2, "Alt"), (4, "Shift"), (8, "Win")]
            .iter()
            .filter_map(|(v, n)| (self.held & v != 0).then_some(*n))
            .collect::<Vec<_>>()
            .join("+")
    }
    pub(in crate::ui) fn press(&mut self, e: KeyEventInfo) {
        let modifier = Self::modifier(e.key);
        self.held |= modifier;
        for (flag, bit) in [
            (InputModifiers::CONTROL, 1),
            (InputModifiers::ALT, 2),
            (InputModifiers::SHIFT, 4),
            (InputModifiers::WINDOWS, 8),
        ] {
            if e.modifiers.contains(flag) {
                self.held |= bit;
            }
        }
        self.error.clear();
        if modifier != 0 {
            if self.held.count_ones() >= 2 {
                self.text = self.current();
            }
            return;
        }
        let key = match e.key.0 {
            0x20 => "Space".into(),
            0x30..=0x39 | 0x41..=0x5a => char::from_u32(e.key.0).unwrap().to_string(),
            0x70..=0x87 => format!("F{}", e.key.0 - 0x6f),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2d => "Insert".into(),
            0x2e => "Delete".into(),
            _ => return,
        };
        if self.held & 11 != 0 {
            self.text = format!("{}+{key}", self.current());
        }
    }
    pub(in crate::ui) fn release(&mut self, e: KeyEventInfo) {
        self.held &= !Self::modifier(e.key);
    }
}
pub(in crate::ui) fn capture(e: KeyEventInfo) -> bool {
    HotkeyModel::modifier(e.key) != 0
        || (!matches!(e.key, VirtualKey::TAB | VirtualKey::ENTER)
            && (e.modifiers.contains(InputModifiers::CONTROL)
                || e.modifiers.contains(InputModifiers::ALT)
                || e.modifiers.contains(InputModifiers::WINDOWS)))
}
pub(in crate::ui) fn draw(s: &State, m: &HotkeyModel, l: &mut Layout) {
    let t = |a, b| tr(s, a, b);
    title_bar::draw(s, l);
    let convert = s.page == Page::HotkeyConvert;
    text(
        l,
        [24, 64, 372, 36],
        if convert {
            t("Phím chuyển mã nhanh", "Convert keys")
        } else {
            t("Đổi phím chuyển", "Change switch keys")
        },
        18.,
        600,
        TextAlignment::Left,
        false,
    );
    text(
        l,
        [24, if convert { 83 } else { 92 }, 372, 48],
        if convert {
            t(
                "Bấm tổ hợp mới rồi Lưu, ví dụ Ctrl + Alt + U.",
                "Press the new keys, then Save. For example: Ctrl + Alt + U.",
            )
        } else {
            t(
                "Bấm tổ hợp mới rồi Lưu, ví dụ Alt + Z hoặc Ctrl + Alt + Shift.",
                "Press the new keys, then Save. For example: Alt + Z or Ctrl + Alt + Shift.",
            )
        },
        14.,
        400,
        TextAlignment::Left,
        true,
    );
    let field_y = if convert { 130 } else { 148 };
    material_field::draw(
        l,
        [24, field_y, 372, 36],
        if convert { "Ctrl+Alt+U" } else { "Alt+Z" },
        &m.text,
        0,
        false,
        true,
    );
    if !m.error.is_empty() {
        text_color(
            l,
            [24, field_y + 50, 372, 22],
            &m.error,
            12.,
            400,
            TextAlignment::Left,
            danger(l),
        );
    }
    let remove = convert && !s.convert_keys.is_empty();
    let y = if !m.error.is_empty() {
        238
    } else if convert {
        194
    } else {
        212
    };
    l.button(
        [if remove { 154 } else { 262 }, y, 62, 36],
        t("Lưu", "Save"),
        Msg::SubmitHotkey,
        Some(true),
    );
    if remove {
        l.button(
            [224, y, 100, 36],
            t("Bỏ phím", "Remove"),
            Msg::Event(Action::HotkeySave(true, String::new())),
            Some(false),
        );
    }
    l.button([332, y, 64, 36], t("Huỷ", "Cancel"), Msg::Hide, Some(false));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(key: VirtualKey, modifiers: InputModifiers) -> KeyEventInfo {
        KeyEventInfo {
            key,
            original_key: key,
            status: PhysicalKeyStatus::default(),
            modifiers,
        }
    }
    #[test]
    fn captures_ctrl_alt_shift_and_key() {
        let mut m = HotkeyModel::new("");
        m.press(event(VirtualKey::CONTROL, InputModifiers::CONTROL));
        m.press(event(VirtualKey::MENU, InputModifiers::NONE));
        m.press(event(VirtualKey::SHIFT, InputModifiers::NONE));
        assert_eq!(m.text, "Ctrl+Alt+Shift");
        m.press(event(VirtualKey::Z, InputModifiers::NONE));
        assert_eq!(m.text, "Ctrl+Alt+Shift+Z");
        m.release(event(VirtualKey::SHIFT, InputModifiers::NONE));
        m.press(event(VirtualKey::U, InputModifiers::NONE));
        assert_eq!(m.text, "Ctrl+Alt+U");
        assert!(!capture(event(VirtualKey::TAB, InputModifiers::CONTROL)));
        assert!(!capture(event(VirtualKey::ENTER, InputModifiers::CONTROL)));
    }
}
