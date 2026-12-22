use easykey2::SettingsWindow;
use slint::ComponentHandle;

#[cfg(windows)]
fn windows_reduced_motion_oracle() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut core::ffi::c_void,
            0,
        )
    };
    ok != 0 && enabled == 0
}

#[cfg(not(windows))]
fn windows_reduced_motion_oracle() -> bool {
    false
}

fn assert_motion_values(ui: &SettingsWindow, reduced: bool) {
    let motion = ui.global::<easykey2::Motion>();
    assert_eq!(motion.get_reduced(), reduced);
    if reduced {
        assert_eq!(motion.get_fast(), 0);
        assert_eq!(motion.get_base(), 0);
        assert_eq!(motion.get_slow(), 0);
    } else {
        assert_eq!(motion.get_fast(), 90);
        assert_eq!(motion.get_base(), 160);
        assert_eq!(motion.get_slow(), 260);
    }
}

#[test]
fn windows_motion_preference_is_copied_and_both_router_states_are_visible() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();

    let os_reduced = windows_reduced_motion_oracle();
    let copied = easykey2::apply_windows_motion_preference(&ui);
    assert_eq!(
        copied, os_reduced,
        "the production copy path reads the real Windows animation setting"
    );
    assert_motion_values(&ui, os_reduced);

    ui.global::<easykey2::Motion>().set_reduced(true);
    assert_motion_values(&ui, true);
    ui.global::<easykey2::Motion>().set_reduced(false);
    assert_motion_values(&ui, false);
}

#[test]
fn motion_change_sync_updates_only_on_real_transitions() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    let mut last = false;
    ui.global::<easykey2::Motion>().set_reduced(false);

    assert!(easykey2::sync_motion_preference_if_changed(
        &ui, &mut last, true
    ));
    assert_motion_values(&ui, true);
    assert!(!easykey2::sync_motion_preference_if_changed(
        &ui, &mut last, true
    ));
    assert_motion_values(&ui, true);
    assert!(easykey2::sync_motion_preference_if_changed(
        &ui, &mut last, false
    ));
    assert_motion_values(&ui, false);
}
