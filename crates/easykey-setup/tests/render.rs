//! Draws every state of the installer window. With `EASYKEY_RENDER_DIR` set
//! the pictures are kept for a person to look at.

use cino_ui::render::{init, render, save, Meta, Variant};
use easykey_setup::{Lang, SetupWindow, Step, Theme};
use slint::ComponentHandle;
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn every_state_draws_and_offers_a_focused_button() {
    init().unwrap();
    let states = [
        ("ready", Step::Ready, false),
        ("installing", Step::Installing, false),
        ("installed", Step::Installed, false),
        ("install-failed", Step::Failed, false),
        ("confirm-removal", Step::ConfirmRemoval, true),
        ("removed", Step::Removed, true),
    ];
    for (name, step, removal) in states {
        for english in [false, true] {
            let ui = SetupWindow::new().unwrap();
            ui.global::<Lang>().set_english(english);
            let variant = Variant {
                dark: english,
                english,
            };
            ui.global::<Theme>().set_dark(variant.dark);
            ui.set_version("2.0.0".into());
            ui.set_legacy_autostart(true);
            ui.set_failure("Windows không nhận bộ gõ mới. EasyKey đã gỡ các tệp vừa chép và máy trở lại như cũ.".into());
            ui.set_removal(removal);
            ui.set_step(step);
            ui.show().unwrap();
            render(ui.window(), 500, 420, 1.0, Duration::from_millis(50)).unwrap();
            assert!(ui.get_main_has_focus(), "{name}");
            if let Some(dir) = std::env::var_os("EASYKEY_RENDER_DIR") {
                let meta = Meta::default().with(variant, 500, 420, 2.0);
                let path = PathBuf::from(dir).join(variant.file_name(name));
                save(ui.window(), &path, &meta).unwrap();
            }
        }
    }
}
