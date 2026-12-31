//! Pictures of the windows, for eyes only:
//! `EASYKEY_PICTURES=folder cargo test -p easykey2 --test pictures`.

use cino_ui::render;
use easykey2::settings::{Settings, ShortcutEntry};
use easykey2::{look, Material, NewVersion, SettingsWindow, TrayWindow};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::path::Path;
use std::time::Duration;

fn news() -> NewVersion {
    let notes: Vec<SharedString> = [
        "Bốn chất liệu: Sứ, Kính, Giấy, Mực",
        "Gõ mượt hơn trong Edge",
    ]
    .map(Into::into)
    .to_vec();
    NewVersion {
        version: "2.0.1".into(),
        size: "8,4 MB".into(),
        notes: ModelRc::new(VecModel::from(notes)),
        problem: Default::default(),
    }
}

#[test]
fn the_windows_as_pictures() {
    let Ok(folder) = std::env::var("EASYKEY_PICTURES") else {
        return;
    };
    let only = std::env::var("EASYKEY_PICTURES_ONLY").unwrap_or_default();
    // Glass over a desktop: the pictures are clear where it shows.
    let clear = std::env::var_os("EASYKEY_PICTURES_CLEAR").is_some();
    render::init().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let save = |window: &slint::Window, name: String, width, height| {
        // A page that was just chosen is made by the first drawing.
        render::render(window, width, height, 1.0, Duration::ZERO).unwrap();
        let picture =
            render::render(window, width, height, 2.0, Duration::from_millis(400)).unwrap();
        std::fs::write(
            Path::new(&folder).join(name + ".png"),
            render::encode_png(&picture),
        )
        .unwrap();
    };
    for index in 0..=look::CLASSIC {
        for dark in [false, true] {
            let look = format!("{index}-{}", if dark { "dark" } else { "light" });
            if !look.contains(&only) {
                continue;
            }
            let mut settings = Settings {
                color_mode: if dark {
                    easykey2::settings::ColorMode::Dark
                } else {
                    easykey2::settings::ColorMode::Light
                },
                shortcuts: [("ko", "không"), ("dc", "được"), ("vn", "Việt Nam")]
                    .map(|(short, full)| ShortcutEntry {
                        trigger: short.into(),
                        replacement: full.into(),
                    })
                    .to_vec(),
                switch_keys: "Ctrl+Alt+Shift".into(),
                ..Settings::default()
            };
            look::choose(&mut settings, index);
            let ui = SettingsWindow::new().unwrap();
            easykey2::apply_settings_to_window(&ui, &settings);
            ui.global::<Material>().set_see_through(clear);
            ui.set_app_known(true);
            ui.set_active_app_name("Google Chrome".into());
            ui.set_input_path("TSF".into());
            ui.show().unwrap();
            // Classic asks for its own size, which is known once it is drawn.
            let shoot = |name: String| {
                let mut size = (440, 528);
                if index == look::CLASSIC {
                    render::render(
                        ui.window(),
                        ui.get_wanted_width().ceil() as u32,
                        528,
                        1.0,
                        Duration::ZERO,
                    )
                    .unwrap();
                    size = (
                        ui.get_wanted_width().ceil() as u32,
                        ui.get_wanted_height().ceil() as u32,
                    );
                }
                save(ui.window(), name, size.0, size.1);
            };
            for page in [0, 9, 1, 2, 3, 4, 5, 6, 7] {
                ui.set_page(page);
                shoot(format!("{look}-page{page}"));
            }
            ui.set_page(0);
            ui.set_paused_note("Đang nhường EasyKey Legacy".into());
            shoot(format!("{look}-note"));
            ui.set_page(4);
            ui.set_new_version(NewVersion {
                version: "2.0.1".into(),
                problem: "Chữ ký của file tải về không khớp nên EasyKey đã xoá file. \
                          Chưa có gì bị thay đổi."
                    .into(),
                ..Default::default()
            });
            shoot(format!("{look}-refused"));
            ui.set_new_version(news());
            shoot(format!("{look}-new"));
            ui.set_page(0);
            shoot(format!("{look}-new-home"));
            ui.set_page(4);
            ui.set_shortcut_sheet_open(true);
            shoot(format!("{look}-shortcuts"));
            ui.hide().unwrap();
            let tray = TrayWindow::new().unwrap();
            easykey2::apply_theme_to_component(&tray, &settings);
            tray.set_method("Telex, Unicode".into());
            let keys: Vec<SharedString> = ["Ctrl", "Alt", "Shift"].map(Into::into).to_vec();
            tray.set_switch_keys(ModelRc::new(VecModel::from(keys)));
            tray.show().unwrap();
            save(tray.window(), format!("{look}-tray"), 368, 380);
            tray.set_note("Ứng dụng này cần quyền Admin".into());
            save(tray.window(), format!("{look}-tray-note"), 368, 420);
            tray.set_note(Default::default());
            tray.set_looking(true);
            tray.set_app_version("2.1.0".into());
            tray.set_update_status("Đang dùng bản mới nhất · kiểm tra lúc 14:05".into());
            save(tray.window(), format!("{look}-tray-looked"), 368, 440);
            tray.set_new_version(news());
            save(tray.window(), format!("{look}-tray-new"), 368, 500);
            tray.hide().unwrap();

            let convert = easykey2::ConvertWindow::new().unwrap();
            easykey2::apply_theme_to_component(&convert, &settings);
            convert.show().unwrap();
            save(convert.window(), format!("{look}-convert"), 860, 560);
            convert.hide().unwrap();
            let keys = easykey2::HotkeyCaptureWindow::new().unwrap();
            easykey2::apply_theme_to_component(&keys, &settings);
            keys.set_hotkey_text("Ctrl+Alt+Shift".into());
            keys.show().unwrap();
            save(keys.window(), format!("{look}-keys"), 420, 274);
            keys.set_for_convert(true);
            keys.set_can_remove(true);
            keys.set_conflict_text(
                "Trùng với phím chuyển chế độ gõ. Hãy chọn một tổ hợp phím khác.".into(),
            );
            // The first drawing makes the line, and with it the height.
            save(keys.window(), format!("{look}-keys-refused"), 420, 274);
            let height = keys.get_wanted_height().ceil() as u32;
            save(keys.window(), format!("{look}-keys-refused"), 420, height);
            keys.hide().unwrap();
            let welcome = easykey2::OnboardingWindow::new().unwrap();
            easykey2::apply_settings_to_onboarding(&welcome, &settings);
            welcome.global::<Material>().set_see_through(clear);
            welcome.show().unwrap();
            save(welcome.window(), format!("{look}-welcome"), 640, 578);
            welcome.hide().unwrap();
        }
    }
}

/// The windows in the README; `tools/readme_pictures.py` puts them together.
#[test]
fn the_windows_of_the_readme() {
    let Ok(folder) = std::env::var("EASYKEY_README") else {
        return;
    };
    render::init().unwrap();
    for variant in render::VARIANTS {
        use easykey2::settings::{ColorMode, UiLanguage};
        let mut settings = Settings {
            color_mode: if variant.dark {
                ColorMode::Dark
            } else {
                ColorMode::Light
            },
            ui_language: if variant.english {
                UiLanguage::English
            } else {
                UiLanguage::Vietnamese
            },
            shortcuts: vec![ShortcutEntry {
                trigger: "vn".into(),
                replacement: "Việt Nam".into(),
            }],
            switch_keys: "Ctrl+Alt+Shift".into(),
            ..Settings::default()
        };
        look::choose(&mut settings, look::CHRISTMAS);
        let save = |window: &slint::Window, name: &str, width, height| {
            render::render(window, width, height, 1.0, Duration::ZERO).unwrap();
            let picture =
                render::render(window, width, height, 2.0, Duration::from_millis(400)).unwrap();
            let path = Path::new(&folder).join(variant.file_name(name));
            std::fs::write(path, render::encode_png(&picture)).unwrap();
        };
        let ui = SettingsWindow::new().unwrap();
        easykey2::apply_settings_to_window(&ui, &settings);
        ui.show().unwrap();
        ui.set_page(0);
        save(ui.window(), "window", 440, 528);
        ui.hide().unwrap();
        let tray = TrayWindow::new().unwrap();
        easykey2::apply_theme_to_component(&tray, &settings);
        tray.set_method("Telex, Unicode".into());
        let keys: Vec<SharedString> = ["Ctrl", "Alt", "Shift"].map(Into::into).to_vec();
        tray.set_switch_keys(ModelRc::new(VecModel::from(keys)));
        tray.show().unwrap();
        save(tray.window(), "tray", 368, 380);
        tray.hide().unwrap();
    }
}
