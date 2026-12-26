use super::*;
macro_rules! tile {
    ($name:literal,$d:expr) => {
        if $d {
            include_bytes!(concat!(
                "../../../../../assets/logo/",
                $name,
                "-dark-tile.png"
            ))
            .as_slice()
        } else {
            include_bytes!(concat!(
                "../../../../../assets/logo/",
                $name,
                "-light-tile.png"
            ))
            .as_slice()
        }
    };
}
pub(super) fn name(s: &State, i: i32) -> &'static str {
    match i {
        0 => tr(s, "Sứ", "Porcelain"),
        1 => tr(s, "Kính", "Glass"),
        2 => tr(s, "Giấy", "Paper"),
        3 => tr(s, "Mực", "Ink"),
        4 => tr(s, "Noel", "Xmas"),
        5 => "Tết",
        _ => tr(s, "Cinder", "Cinder"),
    }
}
pub(super) fn draw(l: &mut Layout, s: &State, y: i32) {
    let kinds = if s.season {
        vec![0, 1, 2, 3, 6, if s.season_kind == 5 { 5 } else { 4 }]
    } else {
        vec![0, 1, 2, 3, 6]
    };
    let cell = if s.season { 56 } else { 68 };
    let width = (cell + 8) * kinds.len() as i32 - 8;
    let x = (440 - width) / 2;
    for (n, i) in kinds.into_iter().enumerate() {
        let x = x + n as i32 * (cell + 8);
        let selected = s.material == i;
        let label = if s.season && s.english && i == 0 {
            "Ceramic"
        } else {
            name(s, i)
        };
        if selected && l.canvas.kind != Kind::Ink {
            layer(l, Part::Well, [x, y, cell, 92], false, false, 8, None);
        }
        let d = s.dark;
        let b = match i {
            0 => tile!("porcelain", d),
            1 => tile!("glass", d),
            2 => tile!("paper", d),
            3 => tile!("ink", d),
            4 => include_bytes!("../../../../../assets/logo/christmas-tile.png").as_slice(),
            5 => tile!("tet", d),
            _ => tile!("cinder", d),
        };
        image(l, [x + (cell - 42) / 2, y + 12, 42, 42], b);
        text(
            l,
            [x, y + 56, cell, 24],
            label,
            12.,
            if selected { 500 } else { 400 },
            TextAlignment::Center,
            !selected,
        );
        if selected && l.canvas.kind == Kind::Ink {
            row_line::draw(l, [x + 4, y + 82, cell - 8, 4], 4);
        }
        toggle_hit(l, [x, y, cell, 92], label, selected, int("material", i));
    }
}
