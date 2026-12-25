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
fn physical_size_matches_windows_scale() {
    for scale in [1., 1.25, 1.5, 2.] {
        let c = Canvas {
            kind: Kind::Porcelain,
            dark: false,
            clear: false,
            contrast: None,
            scale,
            width: 440,
            height: 528,
            layers: vec![],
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
        clear: false,
        contrast: None,
        width: 64,
        height: 40,
        layers: vec![],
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
