//! The installer window. The steps themselves are in `easykey-install`.

slint::include_modules!();

#[path = "../../easykey2/src/marks.rs"]
mod marks;

use slint::ComponentHandle;

/// Set the font and the look, before the window is shown.
pub fn dress(ui: &SetupWindow) {
    let theme = ui.global::<Theme>();
    theme.set_font("Be Vietnam Pro".into());
    theme.set_classic(true);
    theme.set_accent(theme.get_accent_first());
    let logo = ui.global::<Logo>();
    let stored = logo.get_stored();
    logo.on_at(move |side| marks::mark_at((0, false, u32::try_from(side).unwrap_or(0)), &stored));
}
