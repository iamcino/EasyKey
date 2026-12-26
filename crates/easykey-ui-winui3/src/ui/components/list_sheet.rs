// EasyKeyListSheet: keep input/description fixed while the list scrolls.
use super::list_range::visible_rows;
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
    l.button(
        [344, y, 76, 36],
        if editing.is_some() {
            t("Lưu", "Save")
        } else {
            t("Thêm", "Add")
        },
        Msg::SubmitList,
        Some(true),
    );
    y += 38;
    let problem = s.value(error_key);
    if !problem.is_empty() {
        text_color(
            l,
            [20, y, 400, 23],
            problem,
            12.,
            500,
            TextAlignment::Left,
            if l.canvas.contrast.is_some() {
                ink(&l.canvas, false)
            } else if s.dark {
                Color::rgb(255, 170, 170)
            } else {
                Color::rgb(154, 29, 33)
            },
        );
        y += 24;
    }
    y += 8;
    let data: Vec<(String, String)> = if shortcuts {
        s.pairs.clone()
    } else {
        s.list(list_key)
            .iter()
            .map(|x| (x.clone(), String::new()))
            .collect()
    };
    let count = data.len();
    let query = if count > 8 {
        fields[2].to_lowercase()
    } else {
        String::new()
    };
    if count > 8 {
        material_field::draw(
            l,
            [20, y, 400, 36],
            t("Tìm trong bảng", "Search the list"),
            &fields[2],
            2,
            false,
            false,
        );
        y += 44;
    }
    let data: Vec<_> = data
        .into_iter()
        .filter(|(a, b)| {
            query.is_empty()
                || a.to_lowercase().contains(&query)
                || b.to_lowercase().contains(&query)
        })
        .collect();
    let list_height = (480 - y).max(120);
    card::draw(l, [20, y, 400, list_height]);
    if data.is_empty() {
        let empty = if count == 0 {
            t("Chưa có mục nào", "Nothing here yet")
        } else {
            t("Không tìm thấy mục nào", "No matching items")
        };
        text(
            l,
            [
                36,
                y + list_height / 2 - if shortcuts && count == 0 { 45 } else { 24 },
                364,
                48,
            ],
            empty,
            14.,
            400,
            TextAlignment::Center,
            true,
        );
        if shortcuts && count == 0 {
            for (i, (a, b)) in [("ko", "không"), ("dc", "được"), ("vn", "Việt Nam")]
                .into_iter()
                .enumerate()
            {
                l.button(
                    [36 + i as i32 * 124, y + list_height / 2 + 9, 120, 38],
                    &format!("{a} → {b}"),
                    Msg::Event(Action::Add(a.into(), b.into())),
                    Some(false),
                );
            }
        }
    } else {
        let mut children: Vec<KeyedView> = Vec::new();
        let width = l.length(376);
        let row_h = l.length(44);
        let viewport = l.length(list_height - 16);
        let bounds = visible_rows(
            data.len(),
            row_h,
            l.scroll_metrics.vertical_offset,
            viewport,
        );
        for (i, (a, b)) in data
            .iter()
            .enumerate()
            .skip(bounds.start)
            .take(bounds.len())
        {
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
            if editing == Some(a.as_str()) {
                let [rr, g, bb] = crate::theme::theme(l.canvas.kind, l.canvas.dark).ink;
                row.push(
                    Border::new()
                        .width(width)
                        .height(row_h)
                        .corner_radius(f64::from(
                            crate::theme::theme(l.canvas.kind, l.canvas.dark).small,
                        ))
                        .background(Color::argb(23, rr, g, bb))
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            if shortcuts {
                let [rr, g, bb] = crate::theme::theme(l.canvas.kind, l.canvas.dark).ink;
                let chip_w = (font_metrics::advance(a, 14., 600) as f64 + 20.).clamp(34., 96.);
                row.push(
                    Border::new()
                        .width(chip_w * f64::from(l.canvas.text_scale))
                        .height(l.length(28))
                        .corner_radius(f64::from(
                            crate::theme::theme(l.canvas.kind, l.canvas.dark).small,
                        ))
                        .background(Color::argb(15, rr, g, bb))
                        .margin(Thickness::new(l.length(4), 0., 0., 0.))
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .vertical_alignment(VerticalAlignment::Center)
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            let left = TextBlock::new()
                .text(a)
                .font_family(font(if shortcuts { 600 } else { 400 }))
                .font_weight(FontWeight::new(if shortcuts { 600 } else { 400 }).unwrap())
                .font_size(14.)
                .foreground(foreground)
                .margin(Thickness::new(
                    l.length(if shortcuts { 14 } else { 6 }),
                    0.,
                    0.,
                    0.,
                ))
                .width(l.length(if shortcuts { 84 } else { 320 }))
                .text_trimming(TextTrimming::CharacterEllipsis)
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
            children.push(keyed(format!("{i}:{a}"), row));
        }
        l.controls.push(
            ScrollView::new()
                .element_ref(l.scroll)
                .width(l.length(376))
                .height(l.length(list_height - 16))
                .margin(l.at(32, y + 8))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .content_orientation(ScrollingContentOrientation::Vertical)
                .horizontal_scroll_bar_visibility(ScrollingScrollBarVisibility::Hidden)
                .vertical_scroll_bar_visibility(ScrollingScrollBarVisibility::Hidden)
                .content(
                    Grid::new()
                        .width(width)
                        .height(row_h * data.len() as f64)
                        .keyed_children(children),
                )
                .into(),
        );
    }
    if !data.is_empty() {
        let header = l.length(y + 8 - l.offset);
        let width = l.length(420);
        let bottom = header + l.length(list_height - 16);
        scroll_chrome::draw(
            s,
            l.scroll_metrics,
            l.scroll_hover,
            l.scroll_drag,
            header,
            width,
            bottom,
            true,
            l.cx,
            &mut l.controls,
        );
    }
    let hint = if shortcuts {
        t("Bấm vào một dòng để sửa", "Click a row to change it")
    } else {
        t(
            "Enter thêm · Delete xoá · Esc đóng",
            "Enter adds · Delete removes · Esc closes",
        )
    };
    text(
        l,
        [20, 484, 310, 26],
        hint,
        12.,
        400,
        TextAlignment::Left,
        true,
    );
    let count_label = if s.english {
        format!("{count} {}", if count == 1 { "item" } else { "items" })
    } else {
        format!("{count} mục")
    };
    text(
        l,
        [330, 484, 90, 26],
        &count_label,
        12.,
        400,
        TextAlignment::Right,
        true,
    );
}
