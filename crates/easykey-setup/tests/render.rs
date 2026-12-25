//! Draws every state of the installer window. With `EASYKEY_RENDER_DIR` set
//! the pictures are kept for a person to look at.

use cino_ui::render::{init, render, save, Meta, Variant, VARIANTS};
use easykey_setup::{Lang, Material, SetupState, SetupWindow, Theme};
use slint::ComponentHandle;
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn every_state_draws() {
    init().unwrap();
    // The material of each: 4 is Christmas, 6 is Cinder.
    let states = [
        ("start", SetupState::Start, 0),
        ("start-christmas", SetupState::Start, 4),
        ("start-cinder", SetupState::Start, 6),
        ("upgrade", SetupState::Upgrade, 1),
        ("working", SetupState::Working, 2),
        ("done", SetupState::Done, 3),
        ("done-christmas", SetupState::Done, 4),
        ("failed", SetupState::Failed, 1),
        ("remove", SetupState::Remove, 0),
        ("removed", SetupState::Removed, 2),
    ];
    for (name, state, kind) in states {
        for english in [false, true] {
            let ui = SetupWindow::new().unwrap();
            ui.global::<Lang>().set_english(english);
            let variant = Variant {
                dark: english,
                english,
            };
            ui.global::<Theme>().set_dark(variant.dark);
            ui.global::<Material>().set_kind(kind);
            ui.set_material(kind);
            ui.set_season(kind == 4);
            ui.set_upgrade(state == SetupState::Upgrade);
            ui.set_version("2.0.0".into());
            ui.set_legacy_autostart(true);
            ui.set_failure("Windows không nhận bộ gõ mới. Máy đã trở lại như cũ.".into());
            ui.set_state(state);
            let stage = easykey_setup::dress(&ui);
            ui.show().unwrap();
            stage.still();
            render(ui.window(), 760, 500, 1.0, Duration::from_millis(50)).unwrap();
            if let Some(dir) = std::env::var_os("EASYKEY_RENDER_DIR") {
                let meta = Meta::default().with(variant, 760, 500, 2.0);
                let path = PathBuf::from(dir).join(variant.file_name(name));
                save(ui.window(), &path, &meta).unwrap();
            }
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
        let ui = SetupWindow::new().unwrap();
        ui.global::<Lang>().set_english(variant.english);
        ui.global::<Theme>().set_dark(variant.dark);
        ui.global::<Material>().set_kind(4);
        ui.set_material(4);
        ui.set_season(true);
        ui.set_state(SetupState::Done);
        let stage = easykey_setup::dress(&ui);
        ui.show().unwrap();
        stage.still();
        let meta = Meta::default().with(variant, 760, 500, 2.0);
        let path = PathBuf::from(&folder).join(variant.file_name("setup"));
        save(ui.window(), &path, &meta).unwrap();
    }
}

/// An update in the season ends with the choice of a theme.
#[test]
fn an_update_in_the_season_draws() {
    init().unwrap();
    let ui = SetupWindow::new().unwrap();
    ui.global::<Material>().set_kind(4);
    ui.set_material(4);
    ui.set_season(true);
    ui.set_upgrade(true);
    ui.set_version("2.0.1".into());
    ui.set_state(SetupState::Upgrade);
    let stage = easykey_setup::dress(&ui);
    ui.show().unwrap();
    for state in [SetupState::Upgrade, SetupState::Working, SetupState::Done] {
        ui.set_state(state);
        render(ui.window(), 760, 500, 1.0, Duration::from_millis(50)).unwrap();
        stage.still();
    }
    if let Some(dir) = std::env::var_os("EASYKEY_RENDER_DIR") {
        let variant = VARIANTS[0];
        let meta = Meta::default().with(variant, 760, 500, 1.0);
        let path = PathBuf::from(dir).join(variant.file_name("updated"));
        save(ui.window(), &path, &meta).unwrap();
    }
}
