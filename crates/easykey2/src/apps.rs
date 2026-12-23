//! What EasyKey does differently in each app: the remembered mode and
//! code table (`docs/spec.md` §3.6) and game mode (§3.9).
//!
//! `settings.mode` and `settings.encoding` are what is in use right now,
//! in the app in front. `default_mode` and `default_encoding` are for apps
//! with no choice of their own, and for every app while the matching
//! "Remember" switch is off.

use crate::settings::{Encoding, Mode, Settings};
use serde::{Deserialize, Serialize};

/// The oldest entry goes when an app past this one gets a choice.
pub const MAX_APP_CHOICES: usize = 500;

/// What the person chose while one app was in front. The app is its
/// executable's file name in lower case.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppChoice {
    pub app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
}

/// What the person wants from EasyKey in one app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppUse {
    Typing,
    Game,
    Off,
}

/// Which keys EasyKey may touch right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Everything,
    /// A game is being played: only Enter and the switch keys are watched.
    Game,
    /// The chat of a game is open.
    Chat,
    /// The person switched EasyKey off in this app.
    Nothing,
}

/// The app in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontApp {
    /// Full path of the executable.
    pub path: String,
    /// The name to show, "Google Chrome".
    pub title: String,
    pub pid: u32,
    /// It runs as administrator and EasyKey does not: Windows keeps its
    /// keys from the hook.
    pub out_of_reach: bool,
}

impl FrontApp {
    pub fn file_name(&self) -> &str {
        file_name(&self.path)
    }

    pub fn key(&self) -> String {
        self.file_name().to_lowercase()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Does this line of the game list mean `app`?
fn names(entry: &str, app: &FrontApp) -> bool {
    let entry = entry.trim().trim_matches('"').replace('/', "\\");
    let name = if entry.contains('\\') {
        app.path.as_str()
    } else {
        app.file_name()
    };
    entry.to_lowercase() == name.to_lowercase()
}

/// `V -> EV -> E -> V`, or between Vietnamese and English only.
pub fn next_mode(mode: Mode, only_two: bool) -> Mode {
    match mode {
        Mode::Vietnamese if only_two => Mode::English,
        Mode::Vietnamese => Mode::Mixed,
        Mode::Mixed => Mode::English,
        Mode::English => Mode::Vietnamese,
    }
}

impl Settings {
    /// Is this app on the game list? An entry is a file name or a full path.
    pub fn is_game(&self, app: &FrontApp) -> bool {
        self.game_mode_apps.iter().any(|entry| names(entry, app))
    }

    /// Is EasyKey switched off in this app?
    pub fn is_off(&self, app: &FrontApp) -> bool {
        self.off_apps.iter().any(|entry| names(entry, app))
    }

    pub fn use_in(&self, app: &FrontApp) -> AppUse {
        if self.is_off(app) {
            AppUse::Off
        } else if self.is_game(app) {
            AppUse::Game
        } else {
            AppUse::Typing
        }
    }

    pub fn set_use_in(&mut self, app: &FrontApp, wanted: AppUse) {
        if self.use_in(app) == wanted {
            return;
        }
        self.game_mode_apps.retain(|entry| !names(entry, app));
        self.off_apps.retain(|entry| !names(entry, app));
        let name = app.file_name().to_owned();
        match wanted {
            AppUse::Typing => {}
            AppUse::Game => self.game_mode_apps.push(name),
            AppUse::Off => self.off_apps.push(name),
        }
    }

    /// `app` came to the front: put its mode and code table in use.
    /// Returns whether anything changed.
    pub fn enter_app(&mut self, app: &FrontApp) -> bool {
        let before = (self.mode, self.encoding);
        let key = app.key();
        let own = self.app_choices.iter().find(|choice| choice.app == key);
        let own_mode = own.and_then(|own| own.mode).filter(|_| self.per_app_mode);
        let own_encoding = own
            .and_then(|own| own.encoding)
            .filter(|_| self.per_app_mode);
        self.mode = self.allowed(own_mode.unwrap_or(self.default_mode));
        self.encoding = own_encoding.unwrap_or(self.default_encoding);
        before != (self.mode, self.encoding)
    }

    /// A mode chosen with the switch keys: it is for the
    /// app in front.
    pub fn choose_mode(&mut self, app: Option<&FrontApp>, mode: Mode) {
        self.mode = mode;
        match app {
            Some(app) if self.per_app_mode => self.own_choice(app).mode = Some(mode),
            _ => self.default_mode = mode,
        }
    }

    pub fn choose_encoding(&mut self, app: Option<&FrontApp>, encoding: Encoding) {
        self.encoding = encoding;
        match app {
            Some(app) if self.per_app_mode => self.own_choice(app).encoding = Some(encoding),
            _ => self.default_encoding = encoding,
        }
    }

    /// A mode chosen in the Settings window: for every app without a choice
    /// of its own, and for the app the person came from.
    pub fn choose_default_mode(&mut self, app: Option<&FrontApp>, mode: Mode) {
        self.mode = mode;
        self.default_mode = mode;
        self.forget(app, |own| own.mode = None);
    }

    pub fn choose_default_encoding(&mut self, app: Option<&FrontApp>, encoding: Encoding) {
        self.encoding = encoding;
        self.default_encoding = encoding;
        self.forget(app, |own| own.encoding = None);
    }

    /// After "Only 2 modes" was turned on.
    pub fn drop_mixed_mode(&mut self) {
        self.mode = self.allowed(self.mode);
        self.default_mode = self.allowed(self.default_mode);
    }

    fn allowed(&self, mode: Mode) -> Mode {
        if self.only_two_modes && mode == Mode::Mixed {
            Mode::Vietnamese
        } else {
            mode
        }
    }

    fn own_choice(&mut self, app: &FrontApp) -> &mut AppChoice {
        let key = app.key();
        let own = match self.app_choices.iter().position(|own| own.app == key) {
            // Newest last, so that the first one is the one to drop.
            Some(index) => self.app_choices.remove(index),
            None => {
                if self.app_choices.len() >= MAX_APP_CHOICES {
                    self.app_choices.remove(0);
                }
                AppChoice {
                    app: key,
                    mode: None,
                    encoding: None,
                }
            }
        };
        let last = self.app_choices.len();
        self.app_choices.push(own);
        &mut self.app_choices[last]
    }

    fn forget(&mut self, app: Option<&FrontApp>, change: impl Fn(&mut AppChoice)) {
        let Some(key) = app.map(FrontApp::key) else {
            return;
        };
        for own in self.app_choices.iter_mut().filter(|own| own.app == key) {
            change(own);
        }
        self.app_choices
            .retain(|own| own.mode.is_some() || own.encoding.is_some());
    }

    /// The settings as the engines get them. Where EasyKey keeps its hands
    /// off, English mode means every key, so shortcuts are off too.
    pub fn for_engines(&self, reach: Reach) -> Settings {
        let mut settings = self.clone();
        if matches!(reach, Reach::Game | Reach::Nothing) {
            settings.mode = Mode::English;
            settings.shortcuts_in_english = false;
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str) -> FrontApp {
        FrontApp {
            path: path.into(),
            ..FrontApp::default()
        }
    }

    fn in_use(settings: &Settings) -> (Mode, Encoding) {
        (settings.mode, settings.encoding)
    }

    #[test]
    fn each_app_gets_its_mode_and_table_back() {
        let (a, b) = (app(r"C:\A\GapAppA.exe"), app(r"C:\B\GapAppB.exe"));
        let mut settings = Settings::default();
        assert!(!settings.enter_app(&a));
        settings.choose_mode(Some(&a), Mode::Mixed);
        settings.choose_encoding(Some(&a), Encoding::Tcvn3);
        // First time in B: the defaults, not what A left behind.
        assert!(settings.enter_app(&b));
        assert_eq!(in_use(&settings), (Mode::Vietnamese, Encoding::Unicode));
        settings.choose_mode(Some(&b), Mode::English);
        settings.choose_encoding(Some(&b), Encoding::VniWindows);
        settings.enter_app(&a);
        assert_eq!(in_use(&settings), (Mode::Mixed, Encoding::Tcvn3));
        // The same program from another folder, in other letter case.
        settings.enter_app(&app(r"D:\new\GAPAPPB.EXE"));
        assert_eq!(in_use(&settings), (Mode::English, Encoding::VniWindows));
    }

    #[test]
    fn one_mode_everywhere_when_remembering_is_off() {
        let (a, b) = (app("a.exe"), app("b.exe"));
        let mut settings = Settings {
            per_app_mode: false,
            ..Settings::default()
        };
        settings.enter_app(&a);
        settings.choose_mode(Some(&a), Mode::English);
        settings.choose_encoding(Some(&a), Encoding::Tcvn3);
        assert!(!settings.enter_app(&b));
        assert_eq!(in_use(&settings), (Mode::English, Encoding::Tcvn3));
        assert!(settings.app_choices.is_empty());
    }

    #[test]
    fn the_settings_window_changes_the_default() {
        let (a, b, c) = (app("a.exe"), app("b.exe"), app("c.exe"));
        let mut settings = Settings::default();
        settings.choose_mode(Some(&a), Mode::Mixed);
        settings.choose_mode(Some(&b), Mode::Mixed);
        settings.choose_default_mode(Some(&b), Mode::English);
        for (app, mode) in [(&a, Mode::Mixed), (&b, Mode::English), (&c, Mode::English)] {
            settings.enter_app(app);
            assert_eq!(settings.mode, mode, "{}", app.path);
        }
    }

    #[test]
    fn a_game_gets_every_key_until_its_chat_is_open() {
        let settings = Settings {
            shortcuts_in_english: true,
            ..Settings::default()
        };
        for reach in [Reach::Game, Reach::Nothing] {
            let engines = settings.for_engines(reach);
            assert_eq!(engines.mode, Mode::English);
            assert!(!engines.shortcuts_in_english);
        }
        for reach in [Reach::Chat, Reach::Everything] {
            assert_eq!(settings.for_engines(reach), settings);
        }
    }

    #[test]
    fn an_app_is_typed_in_or_a_game_or_off() {
        let mut settings = Settings::default();
        let keepass = app(r"C:\Program Files\KeePass\KeePass.exe");
        assert_eq!(settings.use_in(&keepass), AppUse::Off, "off from the start");
        settings.set_use_in(&keepass, AppUse::Typing);
        assert_eq!(settings.use_in(&keepass), AppUse::Typing);

        let game = app(r"C:\Games\Dota 2\dota2.exe");
        let lists = (settings.game_mode_apps.len(), settings.off_apps.len());
        settings.set_use_in(&game, AppUse::Game);
        assert_eq!(settings.use_in(&game), AppUse::Game);
        settings.set_use_in(&game, AppUse::Off);
        assert_eq!(settings.use_in(&game), AppUse::Off);
        assert!(!settings.is_game(&game), "never on both lists");
        settings.set_use_in(&game, AppUse::Typing);
        assert_eq!(
            (settings.game_mode_apps.len(), settings.off_apps.len()),
            lists
        );
    }

    #[test]
    fn a_game_entry_with_a_folder_means_that_one_file() {
        let settings = Settings {
            game_mode_apps: vec![r#""C:/Games/play.exe""#.into()],
            ..Settings::default()
        };
        assert!(settings.is_game(&app(r"c:\games\Play.exe")));
        assert!(!settings.is_game(&app(r"C:\Other\play.exe")));
    }

    #[test]
    fn two_modes_leave_out_mixed() {
        assert_eq!(next_mode(Mode::Vietnamese, false), Mode::Mixed);
        assert_eq!(next_mode(Mode::Mixed, false), Mode::English);
        assert_eq!(next_mode(Mode::English, false), Mode::Vietnamese);
        assert_eq!(next_mode(Mode::Vietnamese, true), Mode::English);
        assert_eq!(next_mode(Mode::English, true), Mode::Vietnamese);
        let a = app("a.exe");
        let mut settings = Settings::default();
        settings.choose_mode(Some(&a), Mode::Mixed);
        settings.only_two_modes = true;
        settings.drop_mixed_mode();
        assert_eq!(settings.mode, Mode::Vietnamese);
        settings.enter_app(&a);
        assert_eq!(settings.mode, Mode::Vietnamese);
    }

    #[test]
    fn the_list_of_apps_does_not_grow_for_ever() {
        let mut settings = Settings::default();
        for i in 0..=MAX_APP_CHOICES {
            settings.choose_mode(Some(&app(&format!("{i}.exe"))), Mode::English);
        }
        assert_eq!(settings.app_choices.len(), MAX_APP_CHOICES);
        assert_eq!(settings.app_choices[0].app, "1.exe");
    }
}
