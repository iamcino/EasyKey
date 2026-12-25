//! The installer window. The steps themselves are in `easykey-install`.

slint::include_modules!();

use cino_ui::scene::mark::{Bar, Mark};
use cino_ui::scene::stage::Stage;
use slint::ComponentHandle;

/// Set the font, the materials and the scene. Keep what it returns as long as
/// the window is open.
#[must_use]
pub fn dress(ui: &SetupWindow) -> Stage {
    cino_ui::bind_materials!(ui.global::<Material>());
    ui.global::<Theme>().set_font("Be Vietnam Pro".into());
    cino_ui::bind_setup!(ui, SetupStage, mark())
}

/// The V of EasyKey. Its right arm is cut once, level: what is above the cut
/// is the acute accent, and that piece falls into place at the end.
fn mark() -> Mark {
    let (left, right, foot) = ([66.0, 88.0], [190.0, 72.0], [118.0, 184.0]);
    let bar = |from, above, below, light, dark| Bar {
        from,
        to: foot,
        radius: 27.8,
        above,
        below,
        tint: [light, dark],
    };
    Mark {
        bars: vec![
            bar(left, -999.0, 999.0, [0.02, 0.27, 0.86], [0.10, 0.38, 0.98]),
            bar(right, 118.0, 999.0, [0.08, 0.56, 1.0], [0.30, 0.74, 1.0]),
            bar(right, -999.0, 110.0, [0.04, 0.70, 0.90], [0.50, 0.90, 1.0]),
        ],
        flow: vec![[50.0, 60.0], foot, [206.0, 44.0]],
        paint: None,
        hat: Some([0.0, 0.0, 1.0]),
        snow: Some([0.0, 0.0, 1.0]),
        adapt: None,
    }
}
