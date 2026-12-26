use easykey_ui_winui3::{run, Action, Handle, Page, State};
use std::{cell::RefCell, rc::Rc};
fn main() -> windows_core::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let dark = has("dark");
    let english = has("en");
    let mut state = State {
        page: if has("reset"){Page::ConfirmReset}else if has("file"){Page::ConfirmShortcutFile}else if has("keys-convert"){Page::HotkeyConvert}else if has("tray"){Page::Tray}else if has("page9"){Page::Settings}else if has("page1"){Page::Shortcuts}else if has("page2"){Page::Apps}else if has("appearance")||has("page3"){Page::Appearance}else if has("page4")||has("new")||has("refused"){Page::System}else if has("page5"){Page::Advanced}else if has("page6"){Page::About}else if has("page7"){Page::Words}else if has("shortcuts")||has("shortcuts-empty")||has("shortcuts-edit")||has("list-empty")||has("list-hover")||has("list-edit")||has("list-error"){Page::ShortcutList}else if has("word-list")||has("words"){Page::WordList}else if has("convert"){Page::Convert}else if has("keys"){Page::HotkeySwitch}else if has("welcome"){Page::Welcome}else{Page::Home},
        material: ["porcelain", "glass", "paper", "ink", "christmas", "tet", "cinder"]
            .iter()
            .position(|n| has(n))
            .unwrap_or(0) as i32,
        dark,
        english,
        language: if english { 2 } else { 1 },
        color_mode: if dark { 2 } else { 1 },
        enabled: true,
        opaque: has("opaque"),
        text_scale: text_scale(),
        reduced_motion: has("still"),
        contrast: has("contrast").then_some([[32; 3], [255; 3], [142, 227, 240], [38, 59, 80]]),
        switch_keys: if has("keys") {"Ctrl+Alt+Shift".into()} else if has("reference") {
            "Ctrl + Alt + Shift".into()
        } else {
            "Ctrl + Shift".into()
        },
        note: if has("note") {
            "Windows Terminal chạy quyền Admin".into()
        } else {
            String::new()
        },
        version: if has("new") || has("refused") {
            "2.0.1".into()
        } else {
            String::new()
        },
        version_size: if has("new") {
            "8,4 MB".into()
        } else {
            String::new()
        },
        version_notes: if has("new") {
            vec![
                "Bốn chất liệu: Sứ, Kính, Giấy, Mực".into(),
                "Gõ mượt hơn trong Edge".into(),
            ]
        } else {
            vec![]
        },
        convert_keys: if has("page5-keys") || has("keys-convert") {"Ctrl+Alt+U".into()} else {String::new()},
        pairs: if has("shortcuts-empty")||has("list-empty") {vec![]} else if has("reference") || has("shortcuts-edit") {
            vec![
                ("ko".into(), "không".into()),
                ("dc".into(), "được".into()),
                ("vn".into(), "Việt Nam".into()),
            ]
        } else {
            (1..=1000)
                .map(|i| (format!("ek{i}"), format!("EasyKey · {i}")))
                .collect()
        },
        lists: if has("word-list") || has("words") { [("word_items", ["iphone","mask","its","hello","chrome","github","windows","fluent","keyboard","easykey","cino","linux"].into_iter().map(|word|format!("{word} › {}",if english {"as typed"} else {"giữ như gõ"})).collect())].into_iter().collect() } else { Default::default() },
        season:has("reference"),
        season_kind:if has("tet"){5}else{4},
        two_modes:has("tray-two"),
        flags:[("app_known",true),("tray_icon",true),("start_with_windows",true),("choose_keyboard",true),("warn_other_ime",true),("auto_update",true),("per_app_mode",true),("switch_notice",true),("correct_previous",true),("smart_typing",true),("esc_restore",true)].into_iter().collect(),
        values:[
            ("active_app_name","Google Chrome".into()),("input_path","TSF".into()),
            ("app_version",if has("welcome"){"2.1.0".into()}else{"2.0.0".into()}),("game_count",if english{"2 games".into()}else{"2 game".into()}),
            ("off_count",if english{"4 apps".into()}else{"4 ứng dụng".into()}),("word_count","0".into()),
            ("learned_count","0".into()),
            ("update_status",if english{"Not checked yet".into()}else{"Chưa kiểm tra".into()}),
            ("version_problem",if has("refused"){"Chữ ký của file tải về không khớp nên EasyKey đã xoá file. Chưa có gì bị thay đổi.".into()}else{String::new()})
        ].into_iter().collect(),
        ..Default::default()
    };
    if has("page7-problem") {
        state.page = Page::Words;
        state.values.insert("word_problem", if english {"Line 3 of the list file cannot be read. Fix it and open this page again. EasyKey keeps using the list from before."} else {"Dòng 3 của tệp danh sách không đọc được. Sửa dòng đó rồi mở lại trang này. EasyKey vẫn dùng danh sách trước đó."}.into());
    }
    if has("page5-keys") {
        state.page = Page::Advanced;
    }
    if has("file") {
        state.values.insert(
            "shortcut_file_question",
            if english {
                "The file has 12 short forms. The list has 3."
            } else {
                "File có 12 chữ tắt. Bảng hiện có 3."
            }
            .into(),
        );
    }
    if has("list-error") {
        state.values.insert(
            "shortcut_error",
            if english {
                "This short form is already there."
            } else {
                "Chữ tắt này đã có."
            }
            .into(),
        );
    }
    if has("words") {
        state.values.insert(
            "word_highlight",
            format!(
                "mask › {}",
                if english {
                    "as typed"
                } else {
                    "giữ như gõ"
                }
            ),
        );
    }
    if has("convert-text") {
        state.page = Page::Convert;
    }
    let convert_text = has("convert-text");
    let reference = has("reference");
    let port = Rc::new(RefCell::new(None::<Handle>));
    let dest = port.clone();
    let local = RefCell::new(state.clone());
    run(
        state,
        has("cpu"),
        move |event| {
            let mut s = local.borrow_mut();
            match event {
                Action::Int("mode", i) | Action::Mode(i) => s.mode = i,
                Action::Int("input_method", i) => s.input_method = i,
                Action::Int("encoding", i) => s.encoding = i,
                Action::Int("material", i) => s.material = i,
                Action::Int("ui_language", i) => {
                    s.language = i;
                    s.english = i == 2;
                }
                Action::Int("color_mode", i) => {
                    s.color_mode = i;
                    s.dark = i == 2 || (i == 0 && dark);
                }
                Action::Bool("shortcuts_enabled", v) => s.enabled = v,
                Action::Bool("only_two_modes", v) => s.two_modes = v,
                Action::Bool(k, v) => {
                    s.flags.insert(k, v);
                }
                Action::UseHere(i) => s.app_use = i,
                Action::ConvertText {
                    source, revision, ..
                } => {
                    if convert_text {
                        if let Some(h) = port.borrow().as_ref() {
                            h.conversion(
                                if source == "TiÕng ViÖt" {
                                    "Tiếng Việt".into()
                                } else {
                                    String::new()
                                },
                                1,
                                revision,
                            );
                        }
                    }
                }
                Action::ClipboardCopy(_) | Action::ClipboardPaste => {} // conversion fixture stays empty; actual app wires conversion
                Action::HotkeySave(convert, text) => {
                    if convert {
                        s.convert_keys = text;
                    } else {
                        s.switch_keys = text;
                    }
                    if let Some(h) = port.borrow().as_ref() {
                        h.hotkey_result(None);
                    }
                }
                Action::OpenPage(page) => {
                    if let Some(h) = port.borrow().as_ref() {
                        let mut next = s.clone();
                        next.page = page;
                        h.another(next);
                    }
                }

                Action::Add(a, b) => s.pairs.push((a, b)),
                Action::Edit(old, a, b) => {
                    if let Some(p) = s.pairs.iter_mut().find(|p| p.0 == old) {
                        *p = (a, b)
                    }
                }
                Action::Remove(old) => s.pairs.retain(|p| p.0 != old),
                _ => {}
            }
            if reference {
                s.shortcut_count = if s.english {
                    "3 items".into()
                } else {
                    "3 mục".into()
                };
            }
            if let Some(h) = port.borrow().as_ref() {
                h.sync(s.clone());
            }
        },
        move |h, _, _| {
            *dest.borrow_mut() = Some(h.clone());
            if convert_text {
                h.paste("TiÕng ViÖt".into());
            }
        },
    )
}

// The standalone sample must not enable Cino UI's Slint-backed windows feature.
// Read the same real accessibility setting as the EasyKey host does.
fn text_scale() -> f32 {
    use windows::{core::w, Win32::System::Registry::*};
    let mut percent = 100u32;
    let mut size = 4u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Accessibility"),
            w!("TextScaleFactor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut percent as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if result.is_ok() {
        (percent as f32 / 100.).clamp(1., 2.25)
    } else {
        1.
    }
}
