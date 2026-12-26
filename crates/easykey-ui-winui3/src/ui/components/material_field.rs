use super::*;
pub(super) fn draw(
    l: &mut Layout,
    r: [i32; 4],
    label: &str,
    value: &str,
    i: usize,
    multiline: bool,
    readonly: bool,
) {
    draw_impl(l, r, label, label, value, i, multiline, readonly, false);
}
pub(super) fn draw_bare(
    l: &mut Layout,
    r: [i32; 4],
    label: &str,
    placeholder: &str,
    value: &str,
    i: usize,
    readonly: bool,
) {
    draw_impl(l, r, label, placeholder, value, i, true, readonly, true);
}
fn draw_impl(
    l: &mut Layout,
    r: [i32; 4],
    label: &str,
    placeholder: &str,
    value: &str,
    i: usize,
    multiline: bool,
    readonly: bool,
    bare: bool,
) {
    let [x, y, w, h] = r;
    let t = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let hotkey = matches!(l.page, Page::HotkeySwitch | Page::HotkeyConvert);
    let active = l.focused_field == Some(i) && (!readonly || hotkey);
    if bare {
        // Convert TextBox sits directly on its Side card; no well, border or Ink rule.
    } else if l.canvas.kind == Kind::Ink {
        rect(l, [x, y + h - 2, w, 1], rgb(t.ink2), 0.);
        rect(
            l,
            [x, y + h - 3, w, 3],
            if active {
                rgb(t.ink)
            } else {
                Color::transparent()
            },
            1.2,
        );
    } else {
        layer(l, Part::Well, r, false, false, 8, Some(t.small));
        let [rr, g, b] = t.ink2;
        let stroke = if active {
            rgb(if hotkey { t.fill } else { t.words })
        } else {
            Color::argb(184, rr, g, b)
        };
        l.controls.push(
            Border::new()
                .width(l.length(w))
                .height(l.length(h))
                .margin(l.at(x, y))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .border_brush(stroke)
                .border_thickness(if active { 1.5 } else { 1. })
                .corner_radius(f64::from(t.small))
                .is_hit_test_visible(false)
                .into(),
        );
    }
    let mut overrides = ResourceOverrides::new();
    for prefix in ["TextControlBackground", "TextControlBorderBrush"] {
        for suffix in ["", "PointerOver", "Focused", "Disabled"] {
            overrides = overrides.set(format!("{prefix}{suffix}"), Color::transparent());
        }
    }
    // Let the native TextBox focused visual state draw its own accent even
    // when a read-only hotkey field's routed focus event is not yet delivered.
    // Do not paint the accent on an unfocused field.
    if hotkey && l.canvas.contrast.is_none() && l.canvas.kind != Kind::Ink {
        overrides = overrides.set("TextControlBorderBrushFocused", rgb(t.fill));
    }
    let color = ink(&l.canvas, false);
    let placeholder_color = if l.canvas.contrast.is_some() {
        color
    } else {
        rgb(t.ink2)
    };
    for suffix in ["", "PointerOver", "Focused", "Disabled"] {
        overrides = overrides.set(
            format!("TextControlPlaceholderForeground{suffix}"),
            placeholder_color,
        );
    }
    let reference = l
        .refs
        .borrow_mut()
        .fields
        .entry((l.page, i))
        .or_insert_with(ElementRef::new)
        .clone();
    let sender = l.cx.sender();
    let submit = l.page.is_list() && i != 2;
    let next_field = l.page == Page::ShortcutList && i == 0;
    let field = TextBox::new()
        .element_ref(&reference)
        .resource_overrides(overrides)
        .font_family(font(400))
        .font_size(14.)
        .foreground(color)
        .width(l.length(w))
        .height(l.length(h))
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Top)
        .automation_name(label)
        .placeholder_text(placeholder)
        .background(Color::transparent())
        .border_thickness(if !bare && l.canvas.contrast.is_some() {
            1.
        } else if hotkey && l.canvas.kind != Kind::Ink {
            1.5
        } else {
            0.
        })
        .padding(if bare {
            Thickness::new(2., 2., 14., 2.)
        } else if !multiline {
            Thickness::new(
                10.,
                (h as f64 - 20.).max(0.) / 2.,
                10.,
                (h as f64 - 20.).max(0.) / 2.,
            )
        } else {
            Thickness::uniform(10.)
        })
        .accepts_return(multiline)
        .text_wrapping(if multiline {
            TextWrapping::Wrap
        } else {
            TextWrapping::NoWrap
        })
        .is_read_only(readonly)
        .text(value)
        .on_text_changed(l.cx.callback(move |v: Rc<str>| Msg::Field(i, v.to_string())));
    let field = if hotkey { field.corner_radius(f64::from(t.small)) } else { field };
    l.controls.push(
        Border::new()
            .margin(l.at(x, y))
            .width(l.length(w))
            .height(l.length(h))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .on_got_focus(l.cx.callback(move |_: FocusEventInfo| Msg::FieldFocus(i, true)))
            .on_lost_focus(l.cx.callback(move |_: FocusEventInfo| Msg::FieldFocus(i, false)))
            .on_preview_key_down(RoutedCallback::new(move |k: KeyEventInfo| {
                if submit && k.key == VirtualKey::ENTER {
                    let _ = sender.send(if next_field {
                        Msg::SubmitFirst
                    } else {
                        Msg::SubmitList
                    });
                    true
                } else {
                    false
                }
            }))
            .content(field)
            .into(),
    );
}
