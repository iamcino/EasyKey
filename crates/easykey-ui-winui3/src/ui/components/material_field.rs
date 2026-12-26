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
    let [x, y, w, h] = r;
    let t = crate::theme::theme(l.canvas.kind, l.canvas.dark);
    let active = l.focused_field == Some(i) && !readonly;
    if l.canvas.kind == Kind::Ink {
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
            rgb(t.words)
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
    let color = ink(&l.canvas, false);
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
        .placeholder_text(label)
        .background(Color::transparent())
        .border_thickness(if l.canvas.contrast.is_some() { 1. } else { 0. })
        .padding(8.)
        .accepts_return(multiline)
        .text_wrapping(if multiline {
            TextWrapping::Wrap
        } else {
            TextWrapping::NoWrap
        })
        .is_read_only(readonly)
        .text(value)
        .on_text_changed(l.cx.callback(move |v: Rc<str>| Msg::Field(i, v.to_string())));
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
                        Msg::FocusField(1)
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
