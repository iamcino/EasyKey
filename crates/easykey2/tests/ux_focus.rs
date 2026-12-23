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
        ElementHandle::find_by_accessible_label(&ui, "Tự động")
            .next()
            .is_some(),
        "the swatch that follows Windows has a Vietnamese accessible name"
    );
}

#[test]
fn the_pages_fit_the_small_window() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = SettingsWindow::new().unwrap();
    ui.show().unwrap();
    let control_types = [
        "EasyKeyRow",
        "EasyKeyToggleRow",
        "ValueRow",
        "EasyKeyTile",
        "AccentChoice",
        "PillButton",
        "EasyKeyTextField",
        "GroupBox",
        "Launcher",
    ];

    // Only the first page has to fit its height: the others scroll.
    const WIDTH: f32 = 480.0;
    const HEIGHT: f32 = 416.0;
    ui.set_app_known(true);

    let mut offenders = Vec::new();
    for page in [0, 1, 2, 3, 4, 5, 6, 7, 9] {
        ui.set_page(page);
        for type_name in control_types {
            for element in ElementHandle::find_by_element_type_name(&ui, type_name) {
                let bottom = element.absolute_position().y + element.size().height;
                let right = element.absolute_position().x + element.size().width;
                if right > WIDTH || (page == 0 && bottom > HEIGHT) {
                    offenders.push(format!(
                        "page {page}: {} '{}' y={:.1} bottom={:.1} right={right:.1}",
                        type_name,
                        element.accessible_label().unwrap_or_default(),
                        element.absolute_position().y,
                        bottom,
                    ));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "controls outside the window: {}",
        offenders.join("; "),
    );
}
