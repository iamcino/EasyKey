use super::*;
pub(in crate::ui) fn draw(s: &State, choice: Option<&'static str>, try_text: &str, l: &mut Layout) {
    let t = |a, b| tr(s, a, b);
    title_bar::draw(s, l);
    layer(
        l,
        Part::Scene,
        [0, 440, 640, 150],
        false,
        false,
        1,
        Some(0.),
    );
    // Wizard has a larger mark and 2-key language picker.
    let logo = if s.dark {
        include_bytes!("../../../../../assets/logo/porcelain-dark.png").as_slice()
    } else {
        include_bytes!("../../../../../assets/logo/porcelain-light.png").as_slice()
    };
    image(l, [32, 56, 40, 40], logo);
    text(
        l,
        [84, 56, 314, 40],
        t("Chào mừng đến với EasyKey", "Welcome to EasyKey"),
        20.,
        600,
        TextAlignment::Left,
        false,
    );
    layer(l, Part::Well, [410, 56, 198, 43], false, false, 2, None);
    l.button(
        [417, 62, 90, 30],
        "Tiếng Việt",
        int("ui_language", 1),
        Some(!s.english),
    );
    l.button(
        [511, 62, 90, 30],
        "English",
        int("ui_language", 2),
        Some(s.english),
    );
    let legacy = if s.flag("legacy_found") { 44 } else { 0 };
    let extra = if choice == Some("input_method") {
        116
    } else {
        0
    };
    card::draw(l, [32, 114, 576, 188 + legacy + extra]);
    let mut y = 117;
    if legacy != 0 {
        material_row::draw(
            l,
            [32, y, 576, 44],
            t(
                "Mang cài đặt từ EasyKey Legacy",
                "Import from EasyKey Legacy",
            ),
            "",
            None,
            None,
            false,
            Msg::Event(Action::OnboardingFinish(
                true,
                true,
                s.input_method,
                s.language,
            )),
            true,
        );
        y += 44;
    }
    choice_row::draw(
        l,
        [32, y, 576, 44],
        t("Kiểu gõ", "Input method"),
        "",
        "input_method",
        &["Telex", "VNI", "Simple Telex"],
        s.input_method,
        choice == Some("input_method"),
    );
    y += 44 + extra;
    material_row::draw(
        l,
        [32, y, 576, 44],
        t("Chuyển bằng phím", "Switch keys"),
        "",
        None,
        Some(&s.switch_keys),
        false,
        Msg::Event(Action::SwitchKeys),
        false,
    );
    y += 44;
    easykey_row::toggle(
        l,
        [32, y, 576, 46],
        t("Icon EasyKey ở khay", "EasyKey icon in the tray"),
        "",
        s.flag("tray_icon"),
        Msg::Event(Action::Bool("tray_icon", !s.flag("tray_icon"))),
    );
    y += 47;
    row_line::draw(l, [48, y - 2, 544, 4], 4);
    easykey_row::toggle(
        l,
        [32, y, 576, 46],
        t("Shortcut trên desktop", "Shortcut on the desktop"),
        "",
        s.flag("on_desktop"),
        Msg::Event(Action::Bool("on_desktop", !s.flag("on_desktop"))),
    );
    y += 68;
    let label = format!(
        "{}{}",
        t("Gõ thử: ", "Try it: "),
        if s.input_method == 1 {
            "xin chao2, tie6ng1 Vie6t5"
        } else {
            "xin chaof, tieengs Vieetj"
        }
    );
    material_field::draw(l, [32, y, 576, 36], &label, try_text, 0, false, false);
    text(
        l,
        [32, y + 54, 350, 36],
        &format!(
            "{} {} · © 2026 Cino",
            t("Phiên bản", "Version"),
            if s.value("app_version").is_empty() {
                "2.0.0"
            } else {
                s.value("app_version")
            }
        ),
        12.,
        400,
        TextAlignment::Left,
        true,
    );
    l.button(
        [395, y + 54, 90, 36],
        t("Cài đặt", "Settings"),
        Msg::Event(Action::OnboardingFinish(
            true,
            false,
            s.input_method,
            s.language,
        )),
        Some(false),
    );
    l.button(
        [493, y + 54, 115, 36],
        t("Bắt đầu gõ", "Start typing"),
        Msg::Event(Action::OnboardingFinish(
            false,
            false,
            s.input_method,
            s.language,
        )),
        Some(true),
    );
}
