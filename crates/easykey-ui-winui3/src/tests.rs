use crate::{canvas::Canvas, theme::theme};
use cino_ui::draw::material::{Kind, Part};

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let luminance = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|v| {
            let s = f64::from(v) / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let ratio = luminance(a) / luminance(b);
    ratio.max(1. / ratio)
}

#[test]
fn selected_labels_use_the_material_foreground() {
    for kind in [Kind::Porcelain, Kind::Paper, Kind::Glass, Kind::Ink] {
        for dark in [false, true] {
            let t = theme(kind, dark);
            assert!(contrast(t.on_fill, t.fill) >= 4.5, "{kind:?} dark={dark}");
        }
    }
}

#[test]
fn desktop_requires_glass_and_permission() {
    for material in 0..4 {
        let mut state = crate::State {
            material,
            ..Default::default()
        };
        assert_eq!(state.wants_glass(), material == 1);
        state.opaque = true;
        assert!(!state.wants_glass());
        state.opaque = false;
        state.contrast = Some([[0; 3]; 4]);
        assert!(!state.wants_glass());
    }
}

#[test]
fn only_main_and_welcome_see_the_blurred_desktop() {
    use crate::Page;
    for (page, expected) in [
        (Page::Home, true),
        (Page::Appearance, true),
        (Page::Welcome, true),
        (Page::Tray, false),
        (Page::Convert, false),
        (Page::HotkeySwitch, false),
        (Page::HotkeyConvert, false),
    ] {
        let state = crate::State {
            material: 1,
            page,
            ..Default::default()
        };
        assert_eq!(state.wants_glass(), expected, "{page:?}");
    }
}

#[test]
fn physical_size_matches_windows_scale() {
    for scale in [1., 1.25, 1.5, 2.] {
        let c = Canvas {
            kind: Kind::Porcelain,
            dark: false,
            clear: false,
            tray: false,
            content_only: false,
            contrast: None,
            scale,
            text_scale: 1.,
            width: 440,
            height: 528,
            layers: vec![],
            scene_opacity: 1.,
            body: None,
        };
        let decoder = png::Decoder::new(std::io::Cursor::new(c.cpu().unwrap()));
        let data = decoder.read_info().unwrap();
        assert_eq!(
            (data.info().width, data.info().height),
            ((440. * scale) as u32, (528. * scale) as u32)
        );
    }
}

#[test]
fn paper_stamp_is_immediate_and_ink_lingers() {
    assert_eq!(theme(Kind::Paper, false).times[1], 0);
    assert_eq!(theme(Kind::Ink, true).times[3], 1300);
}

#[test]
fn cpu_clips_shadows_and_keeps_the_selected_state() {
    let mut c = Canvas {
        kind: Kind::Paper,
        dark: false,
        scale: 1.25,
        text_scale: 1.,
        clear: false,
        tray: false,
        content_only: false,
        contrast: None,
        width: 64,
        height: 40,
        layers: vec![],
        scene_opacity: 1.,
            body: None,
    };
    c.layer(Part::Key, [0, 0, 64, 40], false, false);
    let off = c.cpu().unwrap();
    c.layers[0].1.on = 1.;
    let on = c.cpu().unwrap();
    assert_ne!(on, off);
    let decoder = png::Decoder::new(std::io::Cursor::new(on));
    let info = decoder.read_info().unwrap();
    assert_eq!((info.info().width, info.info().height), (80, 50));
}

#[test]
fn tray_cpu_has_zero_alpha_outside_the_card() {
    for kind in [Kind::Porcelain, Kind::Glass, Kind::Paper, Kind::Ink] {
        let mut c = Canvas {
            kind,
            dark: false,
            scale: 1.,
            text_scale: 1.,
            clear: true,
            tray: true,
            content_only: false,
            contrast: None,
            width: 368,
            height: 312,
            layers: vec![],
            scene_opacity: 1.,
            body: None,
        };
        c.layer(Part::Card, [24, 24, 320, 264], false, false);
        let bytes = c.cpu().unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut rgba = vec![0; decoder.output_buffer_size().unwrap()];
        let info = decoder.next_frame(&mut rgba).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        // The core's shadow may reach the very edge; test the corner, not the
        // edge alongside the card. The center must contain the card.
        assert_eq!(rgba[3], 0, "{kind:?}");
        assert!(rgba[((156 * 368 + 184) * 4 + 3) as usize] > 0, "{kind:?}");
    }
}

#[test]
fn text_geometry_and_core_surface_share_logical_scale() {
    let mut canvas = Canvas {
        scale: 1.25,
        text_scale: 2.,
        clear: false,
        tray: false,
        content_only: false,
        contrast: None,
        width: 880,
        height: 1056,
        dark: false,
        kind: Kind::Paper,
        layers: vec![],
        scene_opacity: 1.,
            body: None,
    };
    canvas.layer(Part::Well, [30, 150, 128, 36], false, false);
    let (at, shape) = &canvas.layers[0];
    assert_eq!(*at, [60., 300.]);
    assert_eq!((shape.width, shape.height), (256., 72.));
}

#[test]
fn scrolling_material_layer_is_clear_away_from_surfaces() {
    let mut canvas = Canvas {
        scale: 1.,
        text_scale: 1.,
        clear: false,
        tray: false,
        content_only: true,
        contrast: None,
        width: 120,
        height: 160,
        dark: false,
        kind: Kind::Porcelain,
        layers: vec![],
        scene_opacity: 1.,
            body: None,
    };
    canvas.layer(Part::Card, [24, 30, 72, 48], false, false);
    let mut reader = png::Decoder::new(std::io::Cursor::new(canvas.cpu().unwrap()))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut rgba).unwrap();
    assert_eq!(rgba[3], 0);
    assert!(rgba[(54 * 120 + 60) * 4 + 3] > 0);
}
#[test]
fn native_window_slots_keep_settings_and_auxiliary_windows_separate() {
    use crate::Page;
    for p in [
        Page::Home,
        Page::Settings,
        Page::Apps,
        Page::Shortcuts,
        Page::Words,
        Page::Advanced,
        Page::About,
        Page::System,
        Page::Appearance,
        Page::ConfirmReset,
        Page::WordList,
    ] {
        assert_eq!(p.slot(), 0);
    }
    let ids = [
        Page::Tray.slot(),
        Page::Convert.slot(),
        Page::HotkeySwitch.slot(),
        Page::HotkeyConvert.slot(),
        Page::Welcome.slot(),
    ];
    assert_eq!(ids, [1, 2, 3, 4, 5]);
}

#[test]
fn ink_wells_are_omitted_centrally() {
    let mut c = Canvas {
        kind: Kind::Ink,
        dark: false,
        clear: true,
        tray: true,
        content_only: false,
        contrast: None,
        scale: 2.,
        text_scale: 1.,
        width: 368,
        height: 380,
        layers: vec![],
        scene_opacity: 1.,
            body: None,
    };
    c.layer(Part::Well, [24, 24, 320, 44], false, false);
    assert!(c.layers.is_empty());
    c.layer(Part::Frame, [24, 24, 320, 316], false, false);
    assert_eq!(c.layers.len(), 1);
}
