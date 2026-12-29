//! How the windows look: the material, light or dark, and the marks.

use crate::settings::{ColorMode, MaterialKind, Mode, Season, Settings};
use crate::{Logo, Material, Theme};
use slint::{ComponentHandle, Global, Image, Model};

/// Give a window the material that is set. Call it for each window that is
/// made, and again after a change.
pub fn dress<C: ComponentHandle + 'static>(ui: &C, settings: &Settings)
where
    for<'a> Theme<'a>: Global<'a, C>,
    for<'a> Material<'a>: Global<'a, C>,
    for<'a> Logo<'a>: Global<'a, C>,
{
    let theme = ui.global::<Theme>();
    let material = ui.global::<Material>();
    theme.set_classic(settings.classic);
    if !material.get_bound() {
        cino_ui::bind_materials!(ui.global::<Material>());
        let logo = ui.global::<Logo>();
        let (marks, tiles) = (logo.get_marks(), logo.get_tiles());
        logo.on_at(move |kind, dark, tile, side| {
            let at = usize::try_from(kind).unwrap_or(0) * 2 + usize::from(dark);
            let from = if tile { &tiles } else { &marks };
            let Some(mark) = from.row_data(at) else {
                return Image::default();
            };
            crate::marks::mark_at((at, tile, u32::try_from(side).unwrap_or(0)), &mark)
        });
    }
    #[cfg(windows)]
    theme.set_text_scale(cino_ui::windows::text_scale_factor());
    theme.set_font("Be Vietnam Pro".into());
    theme.set_dark(match settings.color_mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::Windows => crate::windows_dark_mode().unwrap_or(true),
    });
    material.set_kind(shown(settings));
    if let Some(season) = seasons_now().first() {
        material.set_season(*season);
    }
    material.set_notice_sounds(settings.sounds);
    material.set_touch_sounds(false);
    // The colour of what the kit draws without a material: the focus ring,
    // the caret.
    let own = theme.get_accents().row_data(0);
    theme.set_accent(
        own.filter(|_| settings.classic)
            .unwrap_or(material.get_fill()),
    );
}

#[cfg(windows)]
thread_local! {
    /// The window, whether the desktop shows through it, and whether it is dark.
    static CLEAR: std::cell::RefCell<Vec<(isize, bool, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Glass lets the desktop show through the window. Solid without a graphics
/// card, where Windows is asked for less transparency, and before Windows 11,
/// which does not round the corners itself (`smooth`).
///
/// Called with every change of the look and of the frame: at first there is no
/// window yet, and Slint may make a new one.
#[cfg(windows)]
pub fn show_desktop<C: ComponentHandle + 'static>(ui: &C, smooth: bool)
where
    for<'a> Theme<'a>: Global<'a, C>,
    for<'a> Material<'a>: Global<'a, C>,
{
    use cino_ui::windows::{set_window_backdrop, should_reduce_transparency, BackdropMode};
    let material = ui.global::<Material>();
    let Some(window) = cino_ui::window::win32_handle(ui.window()) else {
        material.set_see_through(false);
        return;
    };
    let dark = ui.global::<Theme>().get_dark();
    let clear = smooth
        && material.get_drawn()
        && material.get_glass()
        && crate::system_win::has_card()
        && !should_reduce_transparency();
    let wanted = (window, clear, dark);
    let known = CLEAR.with_borrow(|all| all.iter().find(|one| one.0 == window).copied());
    // Nothing to take back from a window that was never clear.
    if known == Some(wanted) || (known.is_none() && !clear) {
        return;
    }
    let mode = if clear {
        BackdropMode::ClearGlass
    } else {
        BackdropMode::None
    };
    let done = set_window_backdrop(ui.window(), mode, dark);
    if let Err(error) = &done {
        tracing::warn!(?error, "the desktop does not show through");
    }
    material.set_see_through(clear && done.is_ok());
    CLEAR.with_borrow_mut(|all| {
        all.retain(|one| one.0 != window);
        all.push(wanted);
    });
}

/// The seasons, and the material that the kit counts after them.
pub const CHRISTMAS: i32 = 4;
pub const TET: i32 = 5;
pub const CINDER: i32 = 6;
/// No material: the clean look.
pub const CLASSIC: i32 = 7;

/// The seasons to choose from now: Christmas in its days, and Tết from the
/// first of December until it is over.
pub fn seasons_now() -> Vec<i32> {
    seasons_on(easykey_install::today::today())
}

fn seasons_on((year, month, day): (i32, u32, u32)) -> Vec<i32> {
    use cino_ui::{material::Kind, season::on};
    let mut seasons = Vec::new();
    if on(year, month, day) == Some(Kind::Christmas) {
        seasons.push(CHRISTMAS);
    }
    let is_tet = |year, month, day| on(year, month, day) == Some(Kind::Tet);
    if easykey_install::today::tet_ahead((year, month, day), is_tet) {
        seasons.push(TET);
    }
    seasons
}

/// What the windows look like now: the material, or the season that the
/// person chose, in its days.
pub fn shown(settings: &Settings) -> i32 {
    let chosen = match settings.season {
        Season::None => None,
        Season::Christmas => Some(CHRISTMAS),
        Season::Tet => Some(TET),
    };
    chosen
        .filter(|season| seasons_now().contains(season))
        .unwrap_or_else(|| index_of(settings.material))
}

/// The person chose this one. A season leaves the material as it was, for
/// the days after it.
pub fn choose(settings: &mut Settings, index: i32) {
    settings.classic = index == CLASSIC;
    if settings.classic {
        return;
    }
    settings.season = match index {
        CHRISTMAS => Season::Christmas,
        TET => Season::Tet,
        _ => Season::None,
    };
    if settings.season == Season::None {
        settings.material = from_index(index);
    }
}

pub fn index_of(material: MaterialKind) -> i32 {
    match material {
        MaterialKind::Porcelain => 0,
        MaterialKind::Glass => 1,
        MaterialKind::Paper => 2,
        MaterialKind::Ink => 3,
        MaterialKind::Cinder => CINDER,
    }
}

pub fn from_index(index: i32) -> MaterialKind {
    match index {
        1 => MaterialKind::Glass,
        2 => MaterialKind::Paper,
        3 => MaterialKind::Ink,
        CINDER => MaterialKind::Cinder,
        _ => MaterialKind::Porcelain,
    }
}

/// The sound of the mode in use, in the material that is set.
pub fn play_mode(settings: &Settings) {
    use cino_ui::sound::{play, Cue};
    let cue = match settings.mode {
        Mode::Vietnamese => Cue::Vietnamese,
        Mode::Mixed => Cue::Mixed,
        Mode::English => Cue::English,
    };
    play(cino_ui::material::Kind::from_index(shown(settings)), cue);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_leaves_the_material_as_it_was() {
        let mut settings = Settings::default();
        choose(&mut settings, 2);
        choose(&mut settings, CLASSIC);
        assert!(settings.classic);
        assert_eq!(settings.material, MaterialKind::Paper);
        let before = shown(&settings);
        choose(&mut settings, before);
        assert!(!settings.classic);
        assert_eq!(shown(&settings), 2);
    }

    /// Off Windows the day is always Christmas.
    #[test]
    fn a_season_shows_in_its_days_only() {
        let mut settings = Settings::default();
        choose(&mut settings, 2);
        choose(&mut settings, CHRISTMAS);
        assert_eq!(shown(&settings), CHRISTMAS);
        choose(&mut settings, TET);
        assert_eq!(shown(&settings), TET);
        assert_eq!(settings.material, MaterialKind::Paper);
        choose(&mut settings, CINDER);
        assert_eq!(shown(&settings), CINDER);
    }

    #[test]
    fn tet_can_be_chosen_from_december_until_it_is_over() {
        assert!(seasons_on((2026, 11, 30)).is_empty());
        assert_eq!(seasons_on((2026, 12, 1)), [CHRISTMAS, TET]);
        assert_eq!(seasons_on((2027, 1, 6)), [CHRISTMAS, TET]);
        assert_eq!(seasons_on((2027, 1, 7)), [TET]);
        assert_eq!(seasons_on((2027, 2, 13)), [TET]);
        assert!(seasons_on((2027, 2, 14)).is_empty());
    }
}
