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
    text_color(
        l,
        [20, y, 400, 26],
        description,
        12.,
        400,
        TextAlignment::Left,
        ground_ink(l),
    );
    y += 28;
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
            400,
            TextAlignment::Left,
            if l.canvas.contrast.is_some() {
                ink(&l.canvas, false)
            } else if s.dark {
                rgb(crate::theme::danger_text(true))
            } else {
                rgb(crate::theme::danger_text(false))
            },
        );
        y += 24;
    }
    y += 8;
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
        if count == 0 {
            let empty = if shortcuts {
                t(
                    "Chưa có chữ tắt nào. Bấm một ví dụ để thêm:",
                    "No short forms yet. Click an example to add it:",
                )
            } else {
                t("Chưa có mục nào", "Nothing here yet")
            };
            text(
                l,
                [
                    36,
                    y + list_height / 2 - if shortcuts { 45 } else { 24 },
                    364,
                    48,
                ],
                empty,
                14.,
                400,
                TextAlignment::Center,
                true,
            );
        }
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
        let row_h = l.length(if shortcuts { 44 } else { 36 });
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
            let theme = crate::theme::theme(l.canvas.kind, l.canvas.dark);
            let hovered = l.list_feedback.hover.as_deref() == Some(a.as_str());
            let focused = l.list_feedback.focus.as_deref() == Some(a.as_str());
            let trash_hover = l.list_feedback.trash.as_deref() == Some(a.as_str());
            let highlight = s.value(match p {
                Page::ShortcutList => "shortcut_highlight",
                Page::WordList | Page::LearnedList => "word_highlight",
                _ => "app_highlight",
            });
            let highlighted = editing == Some(a.as_str())
                || (!highlight.is_empty()
                    && if shortcuts {
                        format!("{a} › {b}") == highlight || a == highlight
                    } else {
                        a == highlight
                    });
            let [rr, g, bb] = theme.ink;
            let hover = Color::argb(if l.canvas.dark { 23 } else { 14 }, rr, g, bb);
            let [rr, g, bb] = theme.fill;
            let fill = Color::argb(46, rr, g, bb);
            row.push(
                Border::new()
                    .width(width)
                    .height(row_h)
                    .corner_radius(8.)
                    .background(if highlighted {
                        fill
                    } else if hovered || focused || trash_hover {
                        hover
                    } else {
                        Color::transparent()
                    })
                    .border_thickness(if focused { 1. } else { 0. })
                    .border_brush(rgb(theme.words))
                    .is_hit_test_visible(false)
                    .into(),
            );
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
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .margin(Thickness::new(l.length(116), 0., 0., 0.))
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .vertical_alignment(VerticalAlignment::Center)
                        .into(),
                );
            }
            let action = if shortcuts {
                Msg::Select(a.clone(), b.clone())
            } else {
                Msg::ListFocusOnly
            };
            row.push(
                Button::new()
                    .style(ButtonStyle::Subtle)
                    .background(Color::transparent())
                    .resource_overrides(clear_button_resources(Color::transparent()))
                    .width(l.length(338))
                    .height(row_h)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .automation_name(&label)
                    .on_click(l.cx.message(action))
                    .into(),
            );

            let mut trash_children: Vec<View> = vec![];
            trash_children.push(
                Button::new()
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(clear_button_resources(Color::transparent()))
                    .background(Color::transparent())
                    .width(l.length(30))
                    .height(l.length(30))
                    .automation_name(t("Xoá", "Remove"))
                    .on_click(l.cx.message(Msg::Event(remove.clone())))
                    .into(),
            );
            if let Some(bytes) = icon_assets::bytes(
                l.canvas.kind,
                l.canvas.dark,
                if trash_hover {
                    "list-delete-danger"
                } else {
                    "list-delete"
                },
            ) {
                trash_children.push(
                    Image::new()
                        .source_data(EncodedImage::new(bytes.to_vec()))
                        .width(l.length(16))
                        .height(l.length(16))
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center)
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            let enter = a.clone();
            let exit = a.clone();
            row.push(
                Border::new()
                    .background(if trash_hover {
                        hover
                    } else {
                        Color::transparent()
                    })
                    .corner_radius(8.)
                    .width(l.length(30))
                    .height(l.length(30))
                    .margin(Thickness::new(l.length(342), 0., 0., 0.))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Center)
                    .on_pointer_entered(l.cx.callback(move |_: PointerEventInfo| {
                        Msg::ListInteraction(ListInteraction::Trash, enter.clone(), true)
                    }))
                    .on_pointer_exited(l.cx.callback(move |_: PointerEventInfo| {
                        Msg::ListInteraction(ListInteraction::Trash, exit.clone(), false)
                    }))
                    .content(Grid::new().children(trash_children))
                    .into(),
            );
            let sender = l.cx.sender();
            let row_enter = a.clone();
            let row_exit = a.clone();
            let gain = a.clone();
            let lose = a.clone();
            let row = Border::new()
                .on_pointer_entered(l.cx.callback(move |_: PointerEventInfo| {
                    Msg::ListInteraction(ListInteraction::Hover, row_enter.clone(), true)
                }))
                .on_pointer_exited(l.cx.callback(move |_: PointerEventInfo| {
                    Msg::ListInteraction(ListInteraction::Hover, row_exit.clone(), false)
                }))
                .on_got_focus(l.cx.callback(move |_: FocusEventInfo| {
                    Msg::ListInteraction(ListInteraction::Focus, gain.clone(), true)
                }))
                .on_lost_focus(l.cx.callback(move |_: FocusEventInfo| {
                    Msg::ListInteraction(ListInteraction::Focus, lose.clone(), false)
                }))
                .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
                    if matches!(event.key, VirtualKey::DELETE | VirtualKey::BACK) {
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
    text_color(
        l,
        [20, 484, 310, 26],
        hint,
        12.,
        400,
        TextAlignment::Left,
        ground_ink(l),
    );
    let count_label = if s.english {
        format!("{count} {}", if count == 1 { "item" } else { "items" })
    } else {
        format!("{count} mục")
    };
    text_color(
        l,
        [330, 484, 90, 26],
        &count_label,
        12.,
        400,
        TextAlignment::Right,
        ground_ink(l),
    );
}
