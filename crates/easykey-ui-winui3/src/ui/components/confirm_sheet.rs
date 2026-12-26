use super::*;
pub(in crate::ui) fn draw(s: &State, l: &mut Layout) {
    let t = |a, b| tr(s, a, b);
    title_bar::draw(s, l);
    let (heading, body, yes, no, act, cancel) = match s.page {
        Page::ConfirmReset => (
            t("Đặt lại mọi cài đặt?", "Reset all settings?"),
            t("Bảng gõ tắt vẫn được giữ.", "Your shortcut list is kept."),
            t("Đặt lại", "Reset"),
            t("Huỷ", "Cancel"),
            Msg::Event(Action::Command("reset_settings")),
            Msg::Page(Page::System),
        ),
        Page::ConfirmShortcutFile => (
            t("Thêm vào hay thay toàn bộ?", "Add or replace?"),
            s.value("shortcut_file_question"),
            t("Thay toàn bộ", "Replace all"),
            t("Thêm vào", "Add"),
            Msg::Event(Action::ShortcutFileAnswer(true)),
            Msg::Event(Action::ShortcutFileAnswer(false)),
        ),
        _ => {
            let undo = s.flag("legacy_imported");
            let same = s.flag("legacy_same");
            let preview = s.value("legacy_preview");
            let heading = if undo {
                t("Bỏ phần đã mang sang?", "Undo the import?")
            } else if same {
                t("Hai bên đã giống nhau", "Both are already the same")
            } else if preview.is_empty() {
                t(
                    "Không đọc được cài đặt cũ",
                    "Your old settings cannot be read",
                )
            } else {
                t(
                    "Mang cài đặt từ EasyKey Legacy?",
                    "Import from EasyKey Legacy?",
                )
            };
            let body = if undo {
                t(
                    "Cài đặt về như trước. Những gì bạn sửa sau đó vẫn giữ.",
                    "Your settings go back. What you changed since then stays.",
                )
            } else if same {
                t("Không có gì để mang sang.", "There is nothing to import.")
            } else if preview.is_empty() {
                t(
                    "Mở EasyKey Legacy bản mới nhất một lần rồi thử lại.",
                    "Open the latest EasyKey Legacy once, then try again.",
                )
            } else {
                preview
            };
            let label = if undo {
                t("Hoàn tác", "Undo")
            } else if same || preview.is_empty() {
                "OK"
            } else {
                t("Mang sang", "Import")
            };
            (
                heading,
                body,
                label,
                t("Huỷ", "Cancel"),
                if undo || !preview.is_empty() && !same {
                    Msg::Event(Action::LegacyImport(undo))
                } else {
                    Msg::Page(Page::System)
                },
                Msg::Page(Page::System),
            )
        }
    };
    let h = if body.chars().count() > 100 { 280 } else { 188 };
    let y = (528 - h) / 2;
    card::draw(l, [32, y, 376, h]);
    text(
        l,
        [52, y + 14, 336, 36],
        heading,
        18.,
        600,
        TextAlignment::Left,
        false,
    );
    text(
        l,
        [52, y + 54, 336, h - 110],
        body,
        14.,
        400,
        TextAlignment::Left,
        false,
    );
    l.button([164, y + h - 50, 100, 36], no, cancel, Some(false));
    l.button([274, y + h - 50, 114, 36], yes, act, Some(true));
}
