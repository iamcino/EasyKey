//! Draws every state of the installer window. With `EASYKEY_RENDER_DIR` set
//! the pictures are kept for a person to look at.

use cino_ui::render::{init, render, save, Meta, Variant, VARIANTS};
use easykey_setup::{Lang, SetupState, SetupWindow, Theme};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SIZE: (u32, u32) = (460, 250);

fn window(variant: Variant, state: SetupState, upgrade: bool) -> SetupWindow {
    let ui = SetupWindow::new().unwrap();
    ui.global::<Lang>().set_english(variant.english);
    ui.global::<Theme>().set_dark(variant.dark);
    ui.set_upgrade(upgrade);
    ui.set_version("2.0.0".into());
    ui.set_failure(
        "Windows không nhận bộ gõ mới. Máy đã trở lại như cũ. Hãy khởi động lại máy rồi thử lại."
            .into(),
    );
    ui.set_state(state);
    easykey_setup::dress(&ui);
    ui
}

fn keep(ui: &SetupWindow, folder: &Path, name: &str, variant: Variant) {
    let meta = Meta::default().with(variant, SIZE.0, SIZE.1, 2.0);
    save(ui.window(), &folder.join(variant.file_name(name)), &meta).unwrap();
}

#[test]
fn every_state_draws() {
    init().unwrap();
    let folder = std::env::var_os("EASYKEY_RENDER_DIR").map(PathBuf::from);
    let states = [
        ("start", SetupState::Start, false),
        ("upgrade", SetupState::Upgrade, true),
        ("working", SetupState::Working, false),
        ("updating", SetupState::Working, true),
        ("done", SetupState::Done, false),
        ("failed", SetupState::Failed, false),
        ("remove", SetupState::Remove, true),
        ("removing", SetupState::Removing, true),
        ("removed", SetupState::Removed, true),
    ];
    for (name, state, upgrade) in states {
        for variant in VARIANTS {
            let ui = window(variant, state, upgrade);
            ui.show().unwrap();
            render(ui.window(), SIZE.0, SIZE.1, 1.0, Duration::from_millis(50)).unwrap();
            if let Some(folder) = &folder {
                keep(&ui, folder, name, variant);
            }
        }
    }
}

/// The longest box, beside an EasyKey Legacy that starts with Windows.
#[test]
fn beside_legacy_it_draws() {
    init().unwrap();
    for (name, state, upgrade) in [
        ("legacy", SetupState::Start, false),
        ("legacy-upgrade", SetupState::Upgrade, true),
    ] {
        let ui = window(VARIANTS[0], state, upgrade);
        ui.set_legacy_autostart(true);
        ui.show().unwrap();
        render(ui.window(), SIZE.0, SIZE.1, 1.0, Duration::from_millis(50)).unwrap();
        if let Some(folder) = std::env::var_os("EASYKEY_RENDER_DIR") {
            keep(&ui, Path::new(&folder), name, VARIANTS[0]);
        }
    }
}

/// The picture at the top of the README, for `tools/readme_pictures.py`.
#[test]
fn the_window_of_the_readme() {
    let Some(folder) = std::env::var_os("EASYKEY_README") else {
        return;
    };
    init().unwrap();
    for variant in VARIANTS {
        let ui = window(variant, SetupState::Start, false);
        // The picture outlives a version.
        ui.set_version("".into());
        ui.show().unwrap();
        keep(&ui, Path::new(&folder), "setup", variant);
    }
}
