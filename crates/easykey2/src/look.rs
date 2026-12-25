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
    if let Some(season) = season_now() {
        material.set_season(season);
    }
    material.set_notice_sounds(settings.sounds);
    material.set_touch_sounds(false);
    // The colour of what the kit draws without a material: the focus ring,
    // the caret.
    theme.set_accent(material.get_fill());
}

/// The seasons, and the material that the kit counts after them.
pub const CHRISTMAS: i32 = 4;
pub const TET: i32 = 5;
pub const CINDER: i32 = 6;

/// The season it is, one of the two, or none.
pub fn season_now() -> Option<i32> {
    let (year, month, day) = easykey_install::today::today();
    cino_ui::season::on(year, month, day).map(|kind| match kind {
        cino_ui::material::Kind::Tet => TET,
        _ => CHRISTMAS,
    })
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
        .filter(|_| chosen == season_now())
        .unwrap_or_else(|| index_of(settings.material))
}

/// The person chose this one. A season leaves the material as it was, for
/// the days after it.
pub fn choose(settings: &mut Settings, index: i32) {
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

    /// Off Windows the day is always Christmas.
    #[test]
    fn a_season_shows_in_its_days_only() {
        let mut settings = Settings::default();
        choose(&mut settings, 2);
        choose(&mut settings, CHRISTMAS);
        assert_eq!(shown(&settings), CHRISTMAS);
        choose(&mut settings, TET);
        assert_eq!(shown(&settings), 2);
        choose(&mut settings, CINDER);
        assert_eq!(shown(&settings), CINDER);
    }
}
