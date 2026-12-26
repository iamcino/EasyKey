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
) {
    material_row::draw(
        l,
        r,
        title,
        options[current.clamp(0, options.len() as i32 - 1) as usize],
        Some(icon),
        None,
        open,
        Msg::Choice(if open { None } else { Some(setting) }),
        true,
    );
    if open {
        for (i, option) in options.iter().enumerate() {
            let q = [r[0] + 16, r[1] + 44 + i as i32 * 34, r[2] - 32, 34];
            if i as i32 == current {
                layer(l, Part::Well, q, false, false, 8, None);
            }
            text(l, q, option, 14., 400, TextAlignment::Center, false);
            hit(l, q, option, int(setting, i as i32));
        }
    }
}
