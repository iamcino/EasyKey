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
    if l.canvas.kind == Kind::Ink {
        // MaterialField draws a separate ruled line; do not paint Part::Well
        // as well (f6829fc gives Well its own brush stroke).
        row_line::draw(l, [x, y + h - 4, w, 4], 8);
    } else {
        layer(l, Part::Well, r, false, false, 8, Some(t.small));
    }
    let mut overrides = ResourceOverrides::new();
    for prefix in ["TextControlBackground", "TextControlBorderBrush"] {
        for suffix in ["", "PointerOver", "Focused", "Disabled"] {
            overrides = overrides.set(format!("{prefix}{suffix}"), Color::transparent());
        }
    }
    let color = ink(&l.canvas, false);
    l.controls.push(
        TextBox::new()
            .resource_overrides(overrides)
            .font_family(font(400))
            .font_size(14.)
            .foreground(color)
            .width(l.length(w))
            .height(l.length(h))
            .margin(l.at(x, y))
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
            .on_text_changed(l.cx.callback(move |v: Rc<str>| Msg::Field(i, v.to_string())))
            .into(),
    );
}
