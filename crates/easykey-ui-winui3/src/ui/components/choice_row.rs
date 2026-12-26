use super::*;
pub(super) fn draw(
    l: &mut Layout,
    r: [i32; 4],
    title: &str,
    icon: &str,
    setting: &'static str,
    options: &[&str],
    current: i32,
    open: bool,
    rule: bool,
) {
    material_row::draw(
        l,
        r,
        title,
        options[current.clamp(0, options.len() as i32 - 1) as usize],
        if icon.is_empty() { None } else { Some(icon) },
        None,
        open,
        Msg::Choice(if open { None } else { Some(setting) }),
        rule,
    );
    if open {
        for (i, option) in options.iter().enumerate() {
            let q = [
                r[0] + if icon.is_empty() { 4 } else { 34 },
                r[1] + 44 + i as i32 * 36,
                r[2] - if icon.is_empty() { 12 } else { 42 },
                36,
            ];
            if i as i32 == current {
                layer(
                    l,
                    Part::Well,
                    [q[0] + 2, q[1] + 2, q[2] - 4, q[3] - 4],
                    false,
                    false,
                    8,
                    Some(crate::theme::theme(l.canvas.kind, l.canvas.dark).small),
                );
                material_row::icon(l, [q[0] + q[2] - 30, q[1] + 10, 16, 16], "check");
            }
            text(
                l,
                [q[0] + 12, q[1], q[2] - 44, q[3]],
                option,
                14.,
                if i as i32 == current { 500 } else { 400 },
                TextAlignment::Left,
                false,
            );
            hit(
                l,
                q,
                option,
                if setting == "use_here" {
                    Msg::Event(Action::UseHere(i as i32))
                } else {
                    int(setting, i as i32)
                },
            );
        }
    }
}
