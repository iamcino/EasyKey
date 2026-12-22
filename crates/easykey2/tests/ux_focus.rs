use easykey2::SettingsWindow;
use i_slint_backend_testing::ElementHandle;
use slint::platform::WindowEvent;
use slint::ComponentHandle;

fn press_tab(window: &slint::Window) {
    window.dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Tab.into(),
    });
}

#[test]
fn keyboard_tab_enters_keyboard_modality_and_focus_rings_are_present() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();

    assert!(!ui.global::<easykey2::InputModality>().get_keyboard());
    press_tab(ui.window());
    assert!(
        ui.global::<easykey2::InputModality>().get_keyboard(),
        "Tab traversal switches the shell into keyboard modality"
    );

    let rings = ElementHandle::find_by_element_type_name(&ui, "FocusRing").count();
    assert!(
        rings > 0,
        "interactive settings controls carry kit FocusRing elements"
    );

    ui.set_page(3);
    let swatches =
        ElementHandle::find_by_element_type_name(&ui, "AccentChoice").collect::<Vec<_>>();
    assert_eq!(swatches.len(), 8, "the accent picker has eight choices");
    assert!(
        swatches
            .iter()
            .all(|swatch| swatch.size().width >= 28.0 && swatch.size().height >= 28.0),
        "accent swatch hit regions are at least 28x28"
    );
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Màu của Windows")
            .next()
            .is_some(),
        "the Windows accent swatch exposes a Vietnamese accessible name"
    );
}

#[test]
fn every_settings_page_keeps_its_controls_inside_the_r2_viewport() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let control_types = [
        "EasyKeyRow",
        "EasyKeyToggleRow",
        "ValueRow",
        "EasyKeyRadioRow",
        "AccentChoice",
        "PillButton",
        "EasyKeyTextField",
        "GroupBox",
    ];

    let mut offenders = Vec::new();
    for page in 0..7 {
        ui.set_page(page);
        for type_name in control_types {
            for element in ElementHandle::find_by_element_type_name(&ui, type_name) {
                let bottom = element.absolute_position().y + element.size().height;
                if bottom > 636.0 {
                    offenders.push(format!(
                        "page {page}: {} '{}' y={:.1} bottom={:.1} h={:.1}",
                        type_name,
                        element.accessible_label().unwrap_or_default(),
                        element.absolute_position().y,
                        bottom,
                        element.size().height,
                    ));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "settings pages violate the y<=636 rule: {}",
        offenders.join("; "),
    );
}
