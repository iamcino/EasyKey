// EasyKeyListSheet: keep input/description fixed while the list scrolls.
use super::*;
pub(in crate::ui) fn draw(
    s: &State,
    fields: &[String; 3],
    editing: Option<&str>,
    word_kind: i32,
    l: &mut Layout,
) {
    let p = s.page;
    let t = |a, b| tr(s, a, b);
    title(l, s, settings_pages::heading(s, p));
    let shortcuts = p == Page::ShortcutList;
    let words = p == Page::WordList;
    let (description, placeholder, list_key, error_key) = match p {
        Page::ShortcutList => (
            t(
                "Gõ chữ tắt rồi phím cách.",
                "Type the short form, then a space.",
            ),
            t("Chữ tắt", "Short form"),
            "",
            "shortcut_error",
        ),
        Page::WordList => {
            if word_kind == 0 {
                (
                    t(
                        "Luôn giữ như bạn gõ, ví dụ: iphone, mask.",
                        "Always stays as typed, for example: iphone, mask.",
                    ),
                    "iphone",
                    "word_items",
                    "word_error",
                )
            } else {
                (
                    t(
                        "Luôn ra tiếng Việt. Nhập có dấu, ví dụ: đắk, ít.",
                        "Always Vietnamese. Enter it with marks, for example: đắk, ít.",
                    ),
                    "đắk",
                    "word_items",
                    "word_error",
                )
            }
        }
        Page::LearnedList => (
            t(
                "EasyKey ưu tiên giữ tiếng Anh cho các từ này, ví dụ: its.",
                "EasyKey prefers English for these words, for example: its.",
            ),
            "its",
            "learned_items",
            "word_error",
        ),
        Page::GameList => (
            t(
                "Thêm tên hoặc đường dẫn exe của game.",
                "Add a game exe name or path.",
            ),
            "game.exe",
            "game_items",
            "app_error",
        ),
        _ => (
            t(
                "Thêm tên hoặc đường dẫn exe của ứng dụng.",
                "Add an app's exe name or path.",
            ),
            "app.exe",
            "off_items",
            "app_error",
        ),
    };
    let mut y = 76;
    text(
        l,
        [20, y, 400, 26],
        description,
        12.,
        400,
        TextAlignment::Left,
        true,
    );
    y += 28;
    if words {
        let options = [t("Giữ như gõ", "As typed"), t("Tiếng Việt", "Vietnamese")];
        layer(l, Part::Well, [62, y, 316, 47], false, false, 2, None);
        for (i, name) in options.iter().enumerate() {
            l.button(
                [69 + i as i32 * 154, y + 6, 150, 34],
                name,
                Msg::SetWordKind(i as i32),
                Some(word_kind == i as i32),
            );
        }
        y += 55;
    }
    if shortcuts {
        material_field::draw(
            l,
            [20, y, 122, 36],
            placeholder,
            &fields[0],
            0,
            false,
            false,
        );
        material_field::draw(
            l,
            [150, y, 186, 36],
            t("Nội dung thay vào", "Full text"),
            &fields[1],
            1,
            false,
            false,
        );
    } else {
        material_field::draw(
            l,
            [20, y, 316, 36],
            placeholder,
            &fields[0],
            0,
            false,
            false,
        );
    }
    let add = match p {
        Page::ShortcutList => {
            if let Some(old) = editing {
                Action::Edit(old.into(), fields[0].clone(), fields[1].clone())
            } else {
                Action::Add(fields[0].clone(), fields[1].clone())
            }
        }
        Page::GameList | Page::OffList => Action::AppAdd(fields[0].clone(), p == Page::OffList),
        Page::LearnedList => Action::WordAdd(fields[0].clone(), 2),
        _ => Action::WordAdd(fields[0].clone(), word_kind),
    };
    l.button(
        [344, y, 76, 36],
        if editing.is_some() {
            t("Lưu", "Save")
        } else {
            t("Thêm", "Add")
        },
        Msg::Event(add),
        Some(true),
    );
    y += 38;
    let problem = s.value(error_key);
    if !problem.is_empty() {
        text(
            l,
            [20, y, 400, 23],
            problem,
            12.,
            500,
            TextAlignment::Left,
            false,
        );
    }
    y += 22;
    let list_height = (480 - y).max(120);
    card::draw(l, [20, y, 400, list_height]);
    let data: Vec<(String, String)> = if shortcuts {
        s.pairs.clone()
    } else {
        s.list(list_key)
            .iter()
            .map(|x| (x.clone(), String::new()))
            .collect()
    };
    if data.is_empty() {
        let empty = if shortcuts {
            t(
                "Chưa có chữ tắt nào. Bấm một ví dụ để thêm:",
                "No short forms yet. Click an example to add it:",
            )
        } else {
            t("Danh sách trống", "The list is empty")
        };
        text(
            l,
            [36, y + 16, 364, 48],
            empty,
            14.,
            400,
            TextAlignment::Left,
            true,
        );
        if shortcuts {
            for (i, (a, b)) in [("ko", "không"), ("dc", "được"), ("vn", "Việt Nam")]
                .into_iter()
                .enumerate()
            {
                l.button(
                    [36, y + 70 + i as i32 * 42, 364, 38],
                    &format!("{a} › {b}"),
                    Msg::Event(Action::Add(a.into(), b.into())),
                    Some(false),
                );
            }
        }
    } else {
        let mut children: Vec<View> = Vec::new();
        let width = l.length(376);
        let row_h = l.length(44);
        for (i, (a, b)) in data.iter().enumerate() {
            let remove = match p {
                Page::ShortcutList => Action::Remove(a.clone()),
                Page::GameList | Page::OffList => Action::AppRemove(a.clone(), p == Page::OffList),
                Page::LearnedList => Action::LearnedRemove(a.clone()),
                _ => Action::WordRemove(a.clone()),
            };
            let foreground = ink(&l.canvas, false);
            let label = if shortcuts {
                format!("{a}, {b}")
            } else {
                a.clone()
            };
            let mut row = Vec::<View>::new();
            let left = TextBlock::new()
                .text(a)
                .font_family(font(500))
                .font_size(14.)
                .foreground(foreground)
                .margin(Thickness::new(l.length(6), 0., 0., 0.))
                .width(l.length(if shortcuts { 105 } else { 320 }))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Center);
            row.push(left.into());
            if shortcuts {
                row.push(
                    TextBlock::new()
                        .text(b)
                        .font_family(font(400))
                        .font_size(14.)
                        .foreground(foreground)
                        .width(l.length(222))
                        .margin(Thickness::new(l.length(116), 0., 0., 0.))
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .vertical_alignment(VerticalAlignment::Center)
                        .into(),
                );
                row.push(
                    Button::new()
                        .style(ButtonStyle::Subtle)
                        .background(Color::transparent())
                        .resource_overrides(clear_button_resources(Color::transparent()))
                        .width(l.length(338))
                        .height(row_h)
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .automation_name(&label)
                        .on_click(l.cx.message(Msg::Select(a.clone(), b.clone())))
                        .into(),
                );
            }
            if let Some(bytes) = icon_assets::bytes(l.canvas.kind, l.canvas.dark, "trash") {
                row.push(
                    Image::new()
                        .source_data(EncodedImage::new(bytes.to_vec()))
                        .width(l.length(18))
                        .height(l.length(18))
                        .margin(Thickness::new(l.length(348), 0., 0., 0.))
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .vertical_alignment(VerticalAlignment::Center)
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            row.push(
                Button::new()
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(clear_button_resources(Color::transparent()))
                    .background(Color::transparent())
                    .width(l.length(30))
                    .height(l.length(30))
                    .margin(Thickness::new(l.length(342), 0., 0., 0.))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Center)
                    .automation_name(t("Xoá", "Delete"))
                    .on_click(l.cx.message(Msg::Event(remove.clone())))
                    .into(),
            );
            let sender = l.cx.sender();
            let row = Border::new()
                .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
                    if event.key == VirtualKey::DELETE {
                        let _ = sender.send(Msg::Event(remove.clone()));
                        true
                    } else {
                        false
                    }
                }))
                .content(Grid::new().children(row))
                .width(width)
                .height(row_h)
                .margin(Thickness::new(0., i as f64 * row_h, 0., 0.))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top);
            children.push(row.into());
        }
        l.controls.push(
            ScrollViewer::new()
                .width(l.length(376))
                .height(l.length(list_height - 16))
                .margin(l.at(32, y + 8))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                .content(
                    Grid::new()
                        .width(width)
                        .height(row_h * data.len() as f64)
                        .children(children),
                )
                .into(),
        );
    }
    if shortcuts {
        text(
            l,
            [20, 484, 400, 26],
            if editing.is_some() {
                t(
                    "Bấm Lưu để sửa, hoặc quay lại.",
                    "Click Save to edit, or go back.",
                )
            } else {
                t("Bấm vào một dòng để sửa", "Click a row to change it")
            },
            12.,
            400,
            TextAlignment::Left,
            true,
        );
    }
}
