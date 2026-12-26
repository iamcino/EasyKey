use easykey_ui_winui3::{run, Action, Handle, Page, State};
use std::{cell::RefCell, rc::Rc};
fn main() -> windows_core::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let dark = has("dark");
    let english = has("en");
    let state = State {
        page: if has("tray") {
            Page::Tray
        } else if has("appearance") {
            Page::Appearance
        } else if has("shortcuts") {
            Page::Shortcuts
        } else {
            Page::Home
        },
        material: ["porcelain", "glass", "paper", "ink"]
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
        switch_keys: "Ctrl + Shift".into(),
        convert_keys: "Ctrl + Shift + F6".into(),
        pairs: (1..=1000)
            .map(|i| (format!("ek{i}"), format!("EasyKey · {i}")))
            .collect(),
        ..Default::default()
    };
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
                Action::Add(a, b) => s.pairs.push((a, b)),
                Action::Edit(old, a, b) => {
                    if let Some(p) = s.pairs.iter_mut().find(|p| p.0 == old) {
                        *p = (a, b)
                    }
                }
                Action::Remove(old) => s.pairs.retain(|p| p.0 != old),
                a => eprintln!("Shell callback {a:?}"),
            }
            if let Some(h) = port.borrow().as_ref() {
                h.sync(s.clone());
            }
        },
        move |h, _, _| *dest.borrow_mut() = Some(h),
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
