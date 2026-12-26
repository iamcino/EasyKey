//! Feature `ui-slint-trial`: the Slint trial shell inside EasyKey.exe.
//!
//! One-way contract (spec): the trial window reports changes, ShellState
//! stores and publishes them, this module plays the stored values back.
//! The window never writes a settings file. Keys keep the trial spellings
//! ("mode", "input-method", "encoding", "material", "color-mode",
//! "ui-language"); values are translated to and from `Settings` here,
//! because the shipped shell numbers language and colour differently.

use crate::settings::{ColorMode, Encoding, InputMethod, Mode, Settings, SettingsStore, UiLanguage};
use crate::{look, ShellState};
use easykey_ui_slint::{
    apply_glass_backdrop, filter_pairs, press_key, set_colours, snap_on, step_animation,
    theme_colours, windows_text_scale, ShortcutPair as TrialPair,
};
use slint::{ComponentHandle, ModelRc, VecModel};
pub use easykey_ui_slint::TrialPaint;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

pub type TrialSettingsWindow = easykey_ui_slint::SettingsWindow;
pub type TrialTrayWindow = easykey_ui_slint::TrayWindow;
pub type DrawState = easykey_ui_slint::ShellState;

pub fn trial_color_mode(mode: ColorMode) -> i32 {
    match mode {
        ColorMode::Light => 0,
        ColorMode::Dark => 1,
        ColorMode::Windows => 2,
    }
}

pub fn color_mode_from_trial(value: i32) -> ColorMode {
    match value {
        0 => ColorMode::Light,
        1 => ColorMode::Dark,
        _ => ColorMode::Windows,
    }
}

pub fn trial_ui_language(settings: &Settings) -> i32 {
    match settings.ui_language {
        UiLanguage::Vietnamese => 0,
        UiLanguage::English => 1,
        UiLanguage::Windows => i32::from(settings.in_english()),
    }
}

pub fn ui_language_from_trial(value: i32) -> UiLanguage {
    match value {
        1 => UiLanguage::English,
        _ => UiLanguage::Vietnamese,
    }
}

pub fn trial_material(settings: &Settings) -> i32 {
    let shown = look::shown(settings);
    if (0..4).contains(&shown) {
        shown
    } else {
        look::index_of(settings.material).clamp(0, 3)
    }
}

pub fn dark_for_trial(settings: &Settings) -> bool {
    match settings.color_mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::Windows => crate::windows_dark_mode().unwrap_or(false),
    }
}

/// Sync the stored mode/material/dark into the draw state. The animated
/// `on`/`press`/`glow` numbers are deliberately left alone: the animation
/// timer moves `on` toward `mode` with the material's theme times, so a
/// sync in the middle of a reaction must not snap it. Callers that need
/// the finished picture at once (startup, the tray picture) use `snap_on`
/// after this.
pub fn sync_draw(draw: &mut DrawState, settings: &Settings) {
    draw.material = trial_material(settings);
    draw.dark = dark_for_trial(settings);
    draw.color_mode = trial_color_mode(settings.color_mode);
    draw.ui_language = trial_ui_language(settings);
    draw.text_scale = windows_text_scale();
    draw.mode = match settings.mode {
        Mode::Vietnamese => 0,
        Mode::Mixed => 1,
        Mode::English => 2,
    };
}

/// Start (or restart) the mode-key reaction on a settings window: ticks
/// the shared `step_animation` rule with the material's theme times,
/// repaints each tick, and stops at rest. Same shape as the standalone
/// shell's animation timer in `easykey-ui-slint/src/main.rs`.
pub fn kick_animation(
    timer: &Rc<slint::Timer>,
    weak: slint::Weak<TrialSettingsWindow>,
    draw: Rc<RefCell<DrawState>>,
    paint: TrialPaint,
) {
    let tick_timer = timer.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), move || {
        let Some(ui) = weak.upgrade() else {
            tick_timer.stop();
            return;
        };
        let reduced = std::env::var_os("EK_REDUCED_MOTION").is_some();
        let settled = step_animation(&mut draw.borrow_mut(), 16.0, reduced);
        paint.mark_dirty();
        ui.window().request_redraw();
        if settled {
            tick_timer.stop();
        }
    });
}

fn trial_pairs(settings: &Settings) -> Vec<TrialPair> {
    settings
        .shortcuts
        .iter()
        .map(|e| TrialPair { key: e.trigger.clone().into(), value: e.replacement.clone().into() })
        .collect()
}

pub fn apply_trial_settings(ui: &TrialSettingsWindow, settings: &Settings) {
    ui.set_mode(match settings.mode {
        Mode::Vietnamese => 0,
        Mode::Mixed => 1,
        Mode::English => 2,
    });
    ui.set_input_method(match settings.input_method {
        InputMethod::Telex => 0,
        InputMethod::Vni => 1,
        InputMethod::SimpleTelex => 2,
    });
    ui.set_encoding(match settings.encoding {
        Encoding::Unicode => 0,
        Encoding::Tcvn3 => 1,
        Encoding::VniWindows => 2,
    });
    ui.set_material(trial_material(settings));
    ui.set_color_mode(trial_color_mode(settings.color_mode));
    ui.set_ui_language(trial_ui_language(settings));
    ui.set_season(look::season_now().is_some());
    ui.set_switch_keys(crate::switch_key_names(settings));
    ui.set_convert_keys(crate::key_names(&settings.convert_keys));
    let pairs = Rc::new(VecModel::from(trial_pairs(settings)));
    ui.set_shortcut_pairs(ModelRc::from(pairs));
}

pub fn apply_trial_panel<S: SettingsStore>(panel: &TrialTrayWindow, shell: &ShellState<S>, new_version: &str) {
    let settings = shell.settings.borrow();
    panel.set_mode(match settings.mode {
        Mode::Vietnamese => 0,
        Mode::Mixed => 1,
        Mode::English => 2,
    });
    panel.set_only_two_modes(settings.only_two_modes);
    panel.set_note(crate::typing_note(&settings, shell).into());
    panel.set_method(crate::notice::method_text(&settings).into());
    panel.set_switch_keys(crate::switch_key_names(&settings));
    panel.set_new_version(new_version.into());
    // The panel follows the stored language and theme colours, like the
    // main window; it used to keep Vietnamese defaults and Porcelain ink.
    panel.set_en(settings.in_english());
    let mut draw = DrawState::default();
    sync_draw(&mut draw, &settings);
    let (_, ink, ink2, _) = theme_colours(draw.kind(), draw.dark);
    panel.set_ink(slint::Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    panel.set_ink2(slint::Color::from_rgb_u8(ink2[0], ink2[1], ink2[2]));
}

fn refresh<S: SettingsStore + 'static>(
    ui: &TrialSettingsWindow,
    shell: &ShellState<S>,
    draw: &Rc<RefCell<DrawState>>,
    paint: &TrialPaint,
) {
    let settings = shell.settings.borrow();
    apply_trial_settings(ui, &settings);
    sync_draw(&mut draw.borrow_mut(), &settings);
    set_colours(ui, &draw.borrow());
    apply_glass_backdrop(ui, &draw.borrow());
    paint.mark_dirty();
    ui.window().request_redraw();
}

/// Wire the SettingsWindow contract to ShellState. `on_applied` runs after
/// every stored change (the host uses it for tray, hook and focus state).
pub fn wire_trial_settings<S: SettingsStore + 'static>(
    ui: &TrialSettingsWindow,
    shell: Rc<ShellState<S>>,
    draw: Rc<RefCell<DrawState>>,
    paint: TrialPaint,
    on_applied: Rc<dyn Fn()>,
) {
    let anim: Rc<slint::Timer> = Rc::new(slint::Timer::default());
    {
        let (shell, weak, draw, paint, applied, anim) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone(), on_applied.clone(), anim.clone());
        ui.on_int_setting_changed(move |key, value| {
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "mode" => {
                        let mode = crate::mode_from_index(value);
                        settings.choose_default_mode(shell.front.borrow().as_ref(), mode);
                    }
                    "input-method" | "input_method" => {
                        settings.input_method = match value {
                            1 => InputMethod::Vni,
                            2 => InputMethod::SimpleTelex,
                            _ => InputMethod::Telex,
                        }
                    }
                    "encoding" => {
                        settings.encoding = match value {
                            1 => Encoding::Tcvn3,
                            2 => Encoding::VniWindows,
                            _ => Encoding::Unicode,
                        }
                    }
                    "material" => look::choose(&mut settings, value),
                    "color-mode" | "color_mode" => settings.color_mode = color_mode_from_trial(value),
                    "ui-language" | "ui_language" => settings.ui_language = ui_language_from_trial(value),
                    _ => return,
                }
            }
            if key.as_str() == "mode" && (0..3).contains(&value) {
                press_key(&mut draw.borrow_mut(), value as usize);
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                refresh(&ui, &shell, &draw, &paint);
                if matches!(key.as_str(), "mode" | "material") {
                    kick_animation(&anim, weak.clone(), draw.clone(), paint.clone());
                }
            }
            applied();
        });
    }
    {
        let (shell, weak, draw, paint, applied) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone(), on_applied.clone());
        ui.on_bool_setting_changed(move |key, value| {
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "shortcuts_enabled" => settings.shortcuts_enabled = value,
                    "only_two_modes" => {
                        settings.only_two_modes = value;
                        settings.drop_mixed_mode();
                    }
                    "tray_icon" => settings.tray_icon = value,
                    _ => return,
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                refresh(&ui, &shell, &draw, &paint);
            }
            applied();
        });
    }
    {
        let (shell, weak) = (shell.clone(), ui.as_weak());
        ui.on_search_changed(move |query| {
            if let Some(ui) = weak.upgrade() {
                let all = trial_pairs(&shell.settings.borrow());
                let rows = filter_pairs(&all, &query);
                ui.set_shortcut_pairs(ModelRc::new(VecModel::from(rows)));
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_shortcut_edit_requested(move |key, value| {
            if let Some(ui) = weak.upgrade() {
                ui.set_new_key(key.clone());
                ui.set_new_value(value);
                ui.set_editing_key(key);
                ui.set_editing_shortcut(true);
            }
        });
    }
    // shortcut-add / shortcut-edit share one store path.
    let store_pair = {
        let (shell, weak, draw, paint, applied) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone(), on_applied.clone());
        Rc::new(move |old: Option<String>, trigger: String, replacement: String| {
            let Some(entry) = crate::shortcut_file::entry(&trigger, &replacement) else {
                return;
            };
            {
                let mut settings = shell.settings.borrow_mut();
                let at = old.as_deref().and_then(|old| {
                    settings.shortcuts.iter().position(|e| e.trigger == old)
                });
                let taken = settings
                    .shortcuts
                    .iter()
                    .enumerate()
                    .any(|(i, e)| e.trigger == entry.trigger && Some(i) != at);
                if taken {
                    return;
                }
                match at {
                    Some(at) => settings.shortcuts[at] = entry,
                    None => settings.shortcuts.push(entry),
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                ui.set_editing_shortcut(false);
                ui.set_editing_key("".into());
                refresh(&ui, &shell, &draw, &paint);
            }
            applied();
        })
    };
    {
        let store_pair = store_pair.clone();
        ui.on_shortcut_add(move |key, value| store_pair(None, key.to_string(), value.to_string()));
    }
    {
        let store_pair = store_pair.clone();
        ui.on_shortcut_edit(move |old, key, value| {
            store_pair(Some(old.to_string()), key.to_string(), value.to_string())
        });
    }
    {
        let (shell, weak, draw, paint, applied) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone(), on_applied.clone());
        ui.on_shortcut_remove(move |key| {
            {
                let mut settings = shell.settings.borrow_mut();
                settings.shortcuts.retain(|e| e.trigger != key.as_str());
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                refresh(&ui, &shell, &draw, &paint);
            }
            applied();
        });
    }
    {
        let (draw, paint, weak) = (draw.clone(), paint.clone(), ui.as_weak());
        ui.on_page_changed(move |page| {
            draw.borrow_mut().page = page;
            paint.mark_dirty();
            if let Some(ui) = weak.upgrade() {
                ui.window().request_redraw();
            }
        });
    }
}

/// Run the trial shell in this process. The host (main.rs) has already
/// selected the Slint backend (which keeps `listen_device_events(Never)`),
/// claimed the single instance and loaded ShellState. `started` is the
/// process-start instant from main(): first-frame timing must include the
/// host startup above, not start counting here.
pub fn run_trial_shell<S: SettingsStore + 'static>(
    shell: Rc<ShellState<S>>,
    show_at_start: bool,
    started: Instant,
) -> Result<(), slint::PlatformError> {
    let ui = TrialSettingsWindow::new()?;
    let draw = Rc::new(RefCell::new(DrawState::default()));
    let paint = TrialPaint::new(started);
    paint.attach(&ui, &draw);
    {
        let settings = shell.settings.borrow();
        apply_trial_settings(&ui, &settings);
        let mut draw = draw.borrow_mut();
        sync_draw(&mut draw, &settings);
        snap_on(&mut draw);
        set_colours(&ui, &draw);
    }
    let applied: Rc<dyn Fn()> = Rc::new(|| {});
    wire_trial_settings(&ui, shell.clone(), draw.clone(), paint.clone(), applied);
    {
        let weak = ui.as_weak();
        ui.on_close_window(move || {
            // Closing hides; tray, hook, pipe and updater keep running.
            if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }
    {
        let (shell, weak, draw, paint) = (shell.clone(), ui.as_weak(), draw.clone(), paint.clone());
        let switch_anim: Rc<slint::Timer> = Rc::new(slint::Timer::default());
        ui.on_switched_by_keys(move || {
            shell.switch_keys();
            if let Some(ui) = weak.upgrade() {
                refresh(&ui, &shell, &draw, &paint);
                // A mode change from the keyboard reacts like a click.
                let mode = draw.borrow().mode;
                if (0..3).contains(&mode) {
                    press_key(&mut draw.borrow_mut(), mode as usize);
                }
                kick_animation(&switch_anim, weak.clone(), draw.clone(), paint.clone());
            }
        });
    }
    {
        let shell = shell.clone();
        ui.on_game_chat(move |open| {
            shell.chat(open);
            #[cfg(windows)]
            crate::hook_win::refresh_shared(&shell.engine_settings(), shell.reach());
        });
    }
    {
        let shell = shell.clone();
        ui.on_word_restored(move |word| shell.remember_restored(&word));
    }
    #[cfg(windows)]
    let _host = crate::trial_host::start(&ui, shell.clone(), draw.clone(), paint.clone());
    if show_at_start {
        ui.show()?;
        apply_glass_backdrop(&ui, &draw.borrow());
        let (paint, draw, weak) = (paint.clone(), draw.clone(), ui.as_weak());
        slint::Timer::single_shot(std::time::Duration::from_millis(30), move || {
            if let Some(ui) = weak.upgrade() {
                paint.paint_now(&ui, &draw);
            }
        });
    }
    slint::run_event_loop_until_quit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn colour_and_language_numbers_translate_both_ways() {
        assert_eq!(trial_color_mode(ColorMode::Light), 0);
        assert_eq!(trial_color_mode(ColorMode::Dark), 1);
        assert_eq!(trial_color_mode(ColorMode::Windows), 2);
        assert_eq!(color_mode_from_trial(2), ColorMode::Windows);
        let mut settings = Settings::default();
        settings.ui_language = UiLanguage::English;
        assert_eq!(trial_ui_language(&settings), 1);
        assert_eq!(ui_language_from_trial(0), UiLanguage::Vietnamese);
    }

    #[test]
    fn sync_draw_follows_mode_and_material_without_snapping_the_reaction() {
        let mut settings = Settings::default();
        settings.mode = Mode::English;
        settings.material = crate::settings::MaterialKind::Glass;
        settings.season = crate::settings::Season::None;
        let mut draw = DrawState { on: [0.5, 0.0, 0.0], press: [0.25, 0.0, 0.0], ..DrawState::default() };
        sync_draw(&mut draw, &settings);
        assert_eq!(draw.mode, 2);
        assert_eq!(draw.material, 1);
        // Mid-reaction numbers survive the sync; the timer finishes them.
        assert_eq!(draw.on, [0.5, 0.0, 0.0]);
        assert_eq!(draw.press, [0.25, 0.0, 0.0]);
        for _ in 0..80 {
            if step_animation(&mut draw, 16.0, false) {
                break;
            }
        }
        assert_eq!(draw.on, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn sync_draw_carries_colour_and_language_for_the_appearance_keys() {
        let mut settings = Settings::default();
        settings.color_mode = ColorMode::Windows;
        settings.ui_language = UiLanguage::English;
        let mut draw = DrawState::default();
        sync_draw(&mut draw, &settings);
        assert_eq!(draw.color_mode, 2);
        assert_eq!(draw.ui_language, 1);
        assert!(draw.text_scale >= 1.0);
        // The appearance page lights exactly the stored choices.
        let page = DrawState { page: 3, ..draw };
        let lit: Vec<f32> = page.items()[2..].iter().map(|(_, s)| s.on).collect();
        assert_eq!(lit, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn tray_style_snap_lights_each_mode() {
        for (mode, want) in [(Mode::Vietnamese, [1.0, 0.0, 0.0]), (Mode::Mixed, [0.0, 1.0, 0.0]), (Mode::English, [0.0, 0.0, 1.0])] {
            let mut settings = Settings::default();
            settings.mode = mode;
            let mut draw = DrawState { tray: true, ..DrawState::default() };
            sync_draw(&mut draw, &settings);
            snap_on(&mut draw);
            assert_eq!(draw.on, want, "{mode:?}");
        }
    }

    #[test]
    fn material_is_clamped_to_the_four_trial_materials() {
        let mut settings = Settings::default();
        settings.material = crate::settings::MaterialKind::Cinder;
        assert!((0..4).contains(&trial_material(&settings)));
        settings.material = crate::settings::MaterialKind::Glass;
        settings.season = crate::settings::Season::None;
        assert_eq!(trial_material(&settings), 1);
    }
}
