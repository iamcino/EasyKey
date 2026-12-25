// Resolved from themes/<id>/theme.json and system/elements.json at the pinned revision.
use cino_ui::draw::material::Kind;
pub struct Theme {
    pub fill: [u8; 3],
    pub ink: [u8; 3],
    pub on_fill: [u8; 3],
    pub times: [u64; 4],
    pub radii: [f32; 3],
}
pub fn theme(kind: Kind, dark: bool) -> Theme {
    match (kind, dark) {
        (Kind::Porcelain, false) => Theme {
            fill: [22, 80, 184],
            ink: [16, 26, 43],
            on_fill: [255, 255, 255],
            times: [60, 190, 170, 420],
            radii: [18f32, 13f32, 14f32],
        },
        (Kind::Porcelain, true) => Theme {
            fill: [47, 98, 196],
            ink: [239, 243, 250],
            on_fill: [255, 255, 255],
            times: [60, 190, 170, 420],
            radii: [18f32, 13f32, 14f32],
        },
        (Kind::Glass, false) => Theme {
            fill: [10, 88, 216],
            ink: [14, 22, 38],
            on_fill: [255, 255, 255],
            times: [90, 300, 220, 420],
            radii: [18f32, 13f32, 14f32],
        },
        (Kind::Glass, true) => Theme {
            fill: [85, 173, 255],
            ink: [244, 247, 253],
            on_fill: [4, 16, 31],
            times: [90, 300, 220, 420],
            radii: [18f32, 13f32, 14f32],
        },
        (Kind::Paper, false) => Theme {
            fill: [178, 58, 34],
            ink: [42, 28, 16],
            on_fill: [255, 250, 240],
            times: [110, 0, 240, 420],
            radii: [5f32, 4f32, 5f32],
        },
        (Kind::Paper, true) => Theme {
            fill: [240, 154, 85],
            ink: [246, 234, 214],
            on_fill: [42, 16, 3],
            times: [110, 0, 240, 420],
            radii: [5f32, 4f32, 5f32],
        },
        (Kind::Ink, false) => Theme {
            fill: [21, 22, 26],
            ink: [18, 19, 23],
            on_fill: [255, 255, 255],
            times: [60, 430, 400, 1300],
            radii: [0f32, 0f32, 13f32],
        },
        (Kind::Ink, true) => Theme {
            fill: [238, 239, 242],
            ink: [240, 240, 242],
            on_fill: [12, 13, 16],
            times: [60, 430, 400, 1300],
            radii: [0f32, 0f32, 13f32],
        },
        _ => theme(Kind::Porcelain, dark),
    }
}
