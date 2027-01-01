pub mod apps;
pub mod convert;
#[cfg(windows)]
pub mod files_win;
#[cfg(windows)]
pub mod focus_win;
pub mod hook;
#[cfg(windows)]
pub mod hook_win;
pub mod ipc;
pub mod keyboard;
pub mod legacy_guard;
pub mod legacy_import;
pub mod look;
pub mod marks;
pub mod notice;
#[cfg(windows)]
pub mod notice_win;
pub mod password;
#[cfg(windows)]
pub mod password_win;
pub mod selector;
pub mod settings;
pub mod shortcut_file;
#[cfg(windows)]
pub mod system_win;
pub mod tray;
pub mod update_reason;
#[cfg(windows)]
pub mod update_win;
pub mod words;

slint::include_modules!();

use crate::apps::{AppUse, FrontApp, Reach};
use crate::ipc::{IpcClient, ShellIpc};
use crate::settings::{
    ColorMode, Encoding, InputMethod, Mode, Settings, SettingsStore, UiLanguage,
};
use crate::words::{WordStore, WordsError};
use easykey_engine::private::{PrivateWords, WordRule};
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub struct ShellState<S: SettingsStore> {
    pub settings: Rc<RefCell<Settings>>,
    pub store: Rc<S>,
    pub ipc: Rc<ShellIpc>,
    pub words: RefCell<WordStore>,
    /// The app in front, EasyKey's own windows and the taskbar left out:
    /// opening Settings does not change it.
    pub front: RefCell<Option<FrontApp>>,
    /// A TIP has typed or could type in that app since it came to the front.
    front_by_tip: Cell<bool>,
    /// The chat of the game in front is open.
    chat_open: Cell<bool>,
    /// Vietnamese or Mixed, for when Windows goes from ENG back to VIE.
    before_english: Cell<Mode>,
    /// Read from a file, while the person is asked what to do with it.
    shortcut_file: RefCell<Vec<settings::ShortcutEntry>>,
    word_file: RefCell<Option<words::WordFile>>,
    /// EasyKey Legacy runs, so EasyKey types nowhere (R-ARCH-4).
    pub legacy_running: Cell<bool>,
    /// Another Vietnamese keyboard that runs next to EasyKey.
    pub other_keyboard: Cell<Option<&'static str>>,
    /// The initial store read failed, so defaults in memory must not overwrite
    /// whatever is stored on disk or in the registry.
    settings_load_failed: Cell<bool>,
}

impl<S: SettingsStore> ShellState<S> {
    pub fn load(store: Rc<S>) -> Self {
        Self::load_with_words(store, WordStore::production())
    }

    pub fn load_with_words(store: Rc<S>, words: WordStore) -> Self {
        Self::load_inner(store, words, false)
    }

    /// Like [`ShellState::load_with_words`], but with an in-process IPC stub
    /// that never opens the Windows named pipe.
    pub fn load_detached(store: Rc<S>, words: WordStore) -> Self {
        Self::load_inner(store, words, true)
    }

    fn load_inner(store: Rc<S>, words: WordStore, detached: bool) -> Self {
        let (loaded, load_failed) = match store.load() {
            Ok(loaded) => (loaded, false),
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "settings load failed; using defaults without overwriting stored settings"
                );
                (
                    crate::settings::LoadedSettings {
                        settings: Settings::default(),
                        repairs: Vec::new(),
                    },
                    true,
                )
            }
        };
        crate::settings::log_repairs(&loaded.repairs);
        let ipc = if detached {
            ShellIpc::detached(loaded.settings.clone())
        } else {
            ShellIpc::new(loaded.settings.clone())
        };
        let shell = Self {
            settings: Rc::new(RefCell::new(loaded.settings)),
            store,
            ipc: Rc::new(ipc),
            words: RefCell::new(words),
            front: RefCell::new(None),
            front_by_tip: Cell::new(false),
            chat_open: Cell::new(false),
            before_english: Cell::new(Mode::Vietnamese),
            shortcut_file: RefCell::default(),
            word_file: RefCell::default(),
            legacy_running: Cell::new(false),
            other_keyboard: Cell::new(None),
            settings_load_failed: Cell::new(load_failed),
        };
        shell.publish_words();
        shell
    }

    pub fn settings_load_failed(&self) -> bool {
        self.settings_load_failed.get()
    }

    /// The user's own words as the engines need them: only what is on.
    pub fn words_snapshot(&self) -> Arc<PrivateWords> {
        let settings = self.settings.borrow();
        self.words
            .borrow()
            .snapshot(settings.private_words, settings.learn_corrections)
    }

    pub fn publish_words(&self) {
        let words = self.words_snapshot();
        #[cfg(windows)]
        crate::hook_win::set_words_shared(words.clone());
        self.ipc.publish_words(words);
    }

    /// A word was taken back with Esc in some app.
    pub fn remember_restored(&self, word: &str) {
        if !self.settings.borrow().learn_corrections {
            return;
        }
        // The word itself never goes to the log.
        match self.words.borrow_mut().learn(word) {
            Ok(()) => {}
            Err(WordsError::NotAWord) => return,
            Err(_) => tracing::warn!("a word taken back with Esc was not saved"),
        }
        self.publish_words();
    }

    pub fn save_and_publish(&self) {
        if self.settings_load_failed.get() {
            tracing::warn!("settings save skipped because initial load failed");
            self.publish_settings();
            self.publish_words();
            return;
        }
        let settings = self.settings.borrow().clone();
        if let Err(err) = self.store.save(&settings) {
            tracing::error!(error = %err, "settings save failed");
            return;
        }
        self.publish_settings();
        self.publish_words();
    }

    fn save_candidate(&self, candidate: Settings) -> Result<(), settings::SettingsError> {
        if self.settings_load_failed.get() {
            return Err(settings::SettingsError::LoadFailed);
        }
        self.store.save(&candidate)?;
        *self.settings.borrow_mut() = candidate;
        self.publish_settings();
        self.publish_words();
        Ok(())
    }

    /// The settings as the engines get them, for the app in front.
    pub fn engine_settings(&self) -> Settings {
        let settings = self.settings.borrow();
        let mut settings = settings.for_engines(self.reach());
        if self.legacy_running.get() {
            // The text service leaves every key to Legacy (R-ARCH-4).
            settings.mode = Mode::English;
            settings.shortcuts_in_english = false;
        }
        settings
    }

    /// Which keys EasyKey may touch in the app in front.
    pub fn reach(&self) -> Reach {
        let front = self.front.borrow();
        let settings = self.settings.borrow();
        match front.as_ref().map(|app| settings.use_in(app)) {
            None | Some(AppUse::Typing) => Reach::Everything,
            Some(AppUse::Off) => Reach::Nothing,
            Some(AppUse::Game) if self.chat_open.get() => Reach::Chat,
            Some(AppUse::Game) => Reach::Game,
        }
    }

    /// The chat of the game in front opened or closed.
    pub fn chat(&self, open: bool) {
        self.chat_open.set(open);
        self.publish_changes();
    }

    /// The switch keys were pressed. In a game they first open the chat, for
    /// games that open it with another key than Enter.
    pub fn switch_keys(&self) {
        let opens_chat = self.reach() == Reach::Game;
        self.chat_open.set(self.chat_open.get() || opens_chat);
        self.change_for_front(|settings, front| {
            let next = match settings.mode {
                Mode::Vietnamese | Mode::Mixed if opens_chat => settings.mode,
                mode => crate::apps::next_mode(mode, settings.only_two_modes),
            };
            settings.choose_mode(front, next);
        });
    }

    /// The person went to ENG or VIE in Windows.
    pub fn follow_windows(&self, english: bool) {
        let mode = self.settings.borrow().mode;
        if english == (mode == Mode::English) {
            return;
        }
        let next = if english {
            Mode::English
        } else {
            self.before_english.get()
        };
        self.change_for_front(|settings, front| settings.choose_mode(front, next));
    }

    fn publish_settings(&self) {
        if let Err(err) = self.ipc.publish_settings(self.engine_settings()) {
            tracing::error!(error = ?err, "settings IPC publish failed");
        }
    }

    /// Another app came to the front. Nothing is written to disk: what it
    /// uses was stored when the person chose it.
    pub fn app_in_front(&self, app: FrontApp) {
        self.settings.borrow_mut().enter_app(&app);
        self.front_by_tip.set(self.ipc.tip_owns(app.pid));
        *self.front.borrow_mut() = Some(app);
        self.chat_open.set(false);
        self.publish_changes();
    }

    /// Tell the TIPs, if they do not know it already.
    pub fn publish_changes(&self) {
        let wanted = self.engine_settings();
        if self
            .ipc
            .snapshot()
            .is_ok_and(|sent| sent.settings != wanted)
        {
            self.publish_settings();
        }
    }

    /// The focus moved to or from a text that a TIP serves, or the person
    /// chose another keyboard. Leaving the app for Settings does not change
    /// how one types in it; `still_in_front` tells the two apart.
    pub fn tip_focus_changed(&self, still_in_front: impl FnOnce(&FrontApp) -> bool) {
        let front = self.front.borrow();
        let Some(app) = front.as_ref() else {
            return;
        };
        let owns = self.ipc.tip_owns(app.pid);
        if owns || still_in_front(app) {
            self.front_by_tip.set(owns);
        }
    }

    /// The person changed a setting for the app in front.
    pub fn change_for_front(&self, change: impl FnOnce(&mut Settings, Option<&FrontApp>)) {
        change(
            &mut self.settings.borrow_mut(),
            self.front.borrow().as_ref(),
        );
        let mode = self.settings.borrow().mode;
        if mode != Mode::English {
            self.before_english.set(mode);
        }
        self.save_and_publish();
    }
}

pub fn other_keyboard_text(settings: &Settings, name: &str) -> String {
    localized(
        settings,
        &format!("Hãy tắt {name} để chữ không bị gõ hai lần"),
        &format!("Quit {name} so marks are not typed twice"),
    )
}

pub fn out_of_reach_text(settings: &Settings) -> String {
    localized(
        settings,
        "Ứng dụng này cần quyền Admin. Bật trong mục Hệ thống",
        "This app needs administrator rights. Turn them on under System",
    )
}

pub fn legacy_running_text(settings: &Settings) -> String {
    localized(
        settings,
        "EasyKey Legacy đang chạy. Tắt nó để gõ bằng EasyKey",
        "EasyKey Legacy is running. Quit it to type with EasyKey",
    )
}

/// The name of an app without what some files write after it: "Paint" for
/// "Paint - A Program to Draw and to Change Pictures".
fn short_name(title: &str) -> String {
    const LONGEST: usize = 24;
    let name = [" - ", " – ", " — ", " | ", ": "]
        .iter()
        .filter_map(|mark| title.find(mark))
        .min()
        .map_or(title, |end| &title[..end])
        .trim();
    let name = if name.is_empty() { title.trim() } else { name };
    if name.chars().count() <= LONGEST {
        return name.to_owned();
    }
    let cut: String = name.chars().take(LONGEST).collect();
    let cut = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(words, _)| words);
    format!("{}…", cut.trim_end())
}

/// Why EasyKey types nowhere now. Empty while it does.
fn paused_note<S: SettingsStore>(settings: &Settings, shell: &ShellState<S>) -> String {
    if !shell.legacy_running.get() {
        return String::new();
    }
    localized(
        settings,
        "Đang nhường EasyKey Legacy",
        "Paused for EasyKey Legacy",
    )
}

/// Why EasyKey types nothing in the app in front, for the panel over it.
/// Empty while it does.
pub fn typing_note<S: SettingsStore>(settings: &Settings, shell: &ShellState<S>) -> String {
    let paused = paused_note(settings, shell);
    let front = shell.front.borrow();
    let Some(app) = front.as_ref().filter(|_| paused.is_empty()) else {
        return paused;
    };
    if settings.is_off(app) {
        localized(settings, "Đang tắt trong ứng dụng này", "Off in this app")
    } else if settings.is_game(app) {
        localized(settings, "Đang ở chế độ game", "Game mode")
    } else if !shell.front_by_tip.get() && app.out_of_reach {
        localized(
            settings,
            "Ứng dụng này cần quyền Admin",
            "This app needs administrator rights",
        )
    } else {
        String::new()
    }
}

/// The "Typing in now" row: which app, by which way, and why.
pub fn apply_front_to_window<S: SettingsStore>(ui: &SettingsWindow, shell: &ShellState<S>) {
    let settings = shell.settings.borrow();
    let front = shell.front.borrow();
    let title = match front.as_ref() {
        Some(app) => short_name(&app.title),
        None => localized(&settings, "Chưa có ứng dụng nào", "No app yet"),
    };
    let (path, reason) = if shell.legacy_running.get() {
        (
            localized(&settings, "Tạm dừng", "Paused"),
            legacy_running_text(&settings),
        )
    } else if front.as_ref().is_some_and(|app| settings.is_off(app)) {
        (
            localized(&settings, "Tắt", "Off"),
            localized(
                &settings,
                "EasyKey không gõ trong ứng dụng này",
                "EasyKey does not type in this app",
            ),
        )
    } else if front.as_ref().is_some_and(|app| settings.is_game(app)) {
        (
            "Game".into(),
            localized(
                &settings,
                "Bấm Enter mở chat để gõ tiếng Việt",
                "Press Enter for chat to type Vietnamese",
            ),
        )
    } else if shell.front_by_tip.get() {
        (
            "TSF".into(),
            localized(
                &settings,
                "Gõ trực tiếp qua Windows",
                "Types directly through Windows",
            ),
        )
    } else if front.as_ref().is_some_and(|app| app.out_of_reach) {
        (
            localized(&settings, "Bị chặn", "Blocked"),
            localized(
                &settings,
                "Cần bật quyền Admin cho EasyKey",
                "EasyKey needs administrator rights here",
            ),
        )
    } else {
        (
            localized(&settings, "Phím", "Keys"),
            localized(
                &settings,
                "Gửi chữ như gõ phím",
                "Sends text as key presses",
            ),
        )
    };
    // Said here for as long as it lasts; the notice is gone in seconds.
    let reason = match shell.other_keyboard.get() {
        Some(name) if settings.warn_other_ime && !shell.legacy_running.get() => {
            other_keyboard_text(&settings, name)
        }
        _ => reason,
    };
    ui.set_paused_note(paused_note(&settings, shell).into());
    ui.set_typing_note(typing_note(&settings, shell).into());
    ui.set_app_known(front.is_some());
    ui.set_app_use(match front.as_ref().map(|app| settings.use_in(app)) {
        None | Some(AppUse::Typing) => 0,
        Some(AppUse::Game) => 1,
        Some(AppUse::Off) => 2,
    });
    ui.set_active_app_name(title.into());
    ui.set_input_path(path.into());
    ui.set_input_path_reason(reason.into());
}

fn shared_string_model(
    items: impl IntoIterator<Item = String>,
) -> slint::ModelRc<slint::SharedString> {
    let rows = items
        .into_iter()
        .map(slint::SharedString::from)
        .collect::<Vec<_>>();
    slint::ModelRc::new(slint::VecModel::from(rows))
}

fn shortcut_display(trigger: &str, replacement: &str) -> String {
    format!("{trigger} › {replacement}")
}

pub fn settings_error_message(settings: &Settings, error: &settings::SettingsError) -> String {
    match error {
        settings::SettingsError::TooManyShortcuts { max, .. } => localized(
            settings,
            &format!("Bảng gõ tắt chỉ lưu tối đa {max} mục."),
            &format!("The shortcut list holds at most {max} items."),
        ),
        settings::SettingsError::TooLarge { .. } => localized(
            settings,
            "Cài đặt quá lớn để lưu (tối đa 1 MB).",
            "Settings are too large to save (at most 1 MB).",
        ),
        settings::SettingsError::LoadFailed => localized(
            settings,
            "Không đọc được cài đặt cũ nên chưa lưu đè.",
            "Previous settings could not be read, so nothing was overwritten.",
        ),
        settings::SettingsError::Json(_)
        | settings::SettingsError::Io(_)
        | settings::SettingsError::Registry { .. } => localized(
            settings,
            "Không lưu được cài đặt.",
            "Settings could not be saved.",
        ),
    }
}

/// Add a pair to the shortcut list, or change the one shown as `old`.
fn put_shortcut(
    ui: &SettingsWindow,
    shell: &ShellState<impl settings::SettingsStore + 'static>,
    old: Option<&str>,
    trigger: &str,
    replacement: &str,
) {
    let trigger_trimmed = trigger.trim().to_lowercase();
    let replacement_trimmed = replacement.trim();
    let entry = shortcut_file::entry(trigger, replacement);
    let trigger = entry.as_ref().map_or("", |entry| &entry.trigger);
    let (at, taken) = {
        let settings = shell.settings.borrow();
        let at = old.and_then(|old| {
            settings
                .shortcuts
                .iter()
                .position(|entry| shortcut_display(&entry.trigger, &entry.replacement) == old)
        });
        let taken = settings
            .shortcuts
            .iter()
            .enumerate()
            .any(|(index, entry)| entry.trigger == trigger && Some(index) != at);
        (at, taken)
    };
    let too_long = entry.is_none()
        && !trigger_trimmed.is_empty()
        && !replacement_trimmed.is_empty()
        && !trigger_trimmed.chars().any(char::is_whitespace)
        && (trigger_trimmed.len() > settings::MAX_SHORTCUT_TRIGGER_BYTES
            || replacement_trimmed.len() > settings::MAX_SHORTCUT_REPLACEMENT_BYTES);
    let problem = if too_long {
        Some((
            "Chữ tắt hoặc nội dung thay vào quá dài.",
            "The short form or full text is too long.",
        ))
    } else if entry.is_none() {
        Some((
            "Nhập đủ hai ô. Chữ tắt không có dấu cách.",
            "Fill in both fields. The short form has no spaces.",
        ))
    } else if taken {
        Some((
            "Chữ tắt này đã có trong bảng.",
            "This short form is already in the list.",
        ))
    } else {
        None
    };
    if let Some((vi, en)) = problem {
        ui.set_shortcut_error(localized(&shell.settings.borrow(), vi, en).into());
        return;
    }
    let Some(entry) = entry else { return };
    let display = shortcut_display(&entry.trigger, &entry.replacement);
    let mut candidate = shell.settings.borrow().clone();
    match at {
        Some(at) => candidate.shortcuts[at] = entry,
        None => candidate.shortcuts.push(entry),
    }
    if let Err(err) = shell.save_candidate(candidate) {
        tracing::error!(error = %err, "settings save failed");
        ui.set_shortcut_error(settings_error_message(&shell.settings.borrow(), &err).into());
        return;
    }
    apply_settings_to_window(ui, &shell.settings.borrow());
    ui.set_shortcut_error("".into());
    ui.set_shortcut_highlight(display.into());
    ui.invoke_settings_applied();
}

/// A file with shortcuts was read. A list that has some already is not
/// touched before the person has said how.
pub fn offer_shortcut_file(
    ui: &SettingsWindow,
    shell: &ShellState<impl SettingsStore + 'static>,
    bytes: &[u8],
) {
    let Some(read) = shortcut_file::read(bytes) else {
        let message = localized(
            &shell.settings.borrow(),
            "File này không có chữ tắt nào. Mỗi dòng cần có dạng ko:không",
            "This file has no shortcuts. Each line has to look like ko:không",
        );
        ui.set_shortcut_file_status(message.into());
        return;
    };
    if read.len() > settings::MAX_SHORTCUTS {
        let message = settings_error_message(
            &shell.settings.borrow(),
            &settings::SettingsError::TooManyShortcuts {
                count: read.len(),
                max: settings::MAX_SHORTCUTS,
            },
        );
        ui.set_shortcut_file_status(message.into());
        return;
    }
    let count = shell.settings.borrow().shortcuts.len();
    if count == 0 {
        put_shortcut_file(ui, shell, read, false);
        return;
    }
    let question = localized(
        &shell.settings.borrow(),
        &format!(
            "File có {} mục, bảng đang có {count} mục. Khi thêm vào, chữ tắt đã có giữ nội dung cũ.",
            read.len()
        ),
        &format!(
            "The file has {} entries and your list has {count}. Adding keeps the text of short forms you already have.",
            read.len()
        ),
    );
    shell.shortcut_file.replace(read);
    ui.set_shortcut_file_question(question.into());
}

fn put_shortcut_file(
    ui: &SettingsWindow,
    shell: &ShellState<impl SettingsStore + 'static>,
    read: Vec<settings::ShortcutEntry>,
    replace: bool,
) {
    let total = read.len();
    let mut candidate = shell.settings.borrow().clone();
    let added = match shortcut_file::put(&mut candidate, read, replace) {
        Ok(added) => added,
        Err(err) => {
            ui.set_shortcut_file_status(
                settings_error_message(&shell.settings.borrow(), &err).into(),
            );
            return;
        }
    };
    if let Err(err) = shell.save_candidate(candidate) {
        tracing::error!(error = %err, "settings save failed");
        ui.set_shortcut_file_status(settings_error_message(&shell.settings.borrow(), &err).into());
        return;
    }
    apply_settings_to_window(ui, &shell.settings.borrow());
    let known = total - added;
    let message = localized(
        &shell.settings.borrow(),
        &match known {
            0 => format!("Đã nạp {added} mục"),
            _ => format!("Đã nạp {added} mục, {known} mục đã có sẵn"),
        },
        &match known {
            0 => format!("{added} added"),
            _ => format!("{added} added, {known} were there already"),
        },
    );
    ui.set_shortcut_file_status(message.into());
    ui.invoke_settings_applied();
}

/// What the "convert" keys do with the copied text: the text to put in its
/// place, if any, and what to tell the person.
pub fn convert_copied(settings: &Settings, copied: Option<&str>) -> (Option<String>, String) {
    let Some(text) = copied.filter(|text| !text.trim().is_empty()) else {
        let message = localized(settings, "Bạn chưa sao chép chữ nào", "No text is copied");
        return (None, message);
    };
    let from = convert::detect(text);
    let converted = convert::decode(text, from);
    if converted == text {
        let message = localized(
            settings,
            "Chữ đã sao chép vốn là Unicode",
            "The copied text is Unicode already",
        );
        return (None, message);
    }
    let from = match from {
        Encoding::Unicode => localized(settings, "Unicode tổ hợp", "Unicode combining"),
        Encoding::Tcvn3 => "TCVN3".into(),
        Encoding::VniWindows => "VNI Windows".into(),
    };
    let message = localized(
        settings,
        &format!("Đã chuyển {from} sang Unicode, bạn dán được rồi"),
        &format!("{from} is now Unicode, ready to paste"),
    );
    (Some(converted), message)
}

fn rule_name(rule: WordRule, vi: bool) -> &'static str {
    match (rule, vi) {
        (WordRule::Keep, true) => "Giữ như gõ",
        (WordRule::Keep, false) => "As typed",
        (WordRule::Vi, true) => "Tiếng Việt",
        (WordRule::Vi, false) => "Vietnamese",
        (_, true) => "Tiếng Anh",
        (_, false) => "English",
    }
}

fn words_message(settings: &Settings, error: &WordsError) -> String {
    match error {
        WordsError::NotAWord => localized(
            settings,
            "Nhập một từ, không có khoảng trắng.",
            "Enter one word with no spaces.",
        ),
        WordsError::AlreadyListed => localized(
            settings,
            "Từ này đã có trong danh sách.",
            "This word is already in the list.",
        ),
        WordsError::Full => localized(settings, "Danh sách đã đầy.", "The list is full."),
        WordsError::BadLine(line) => localized(
            settings,
            &format!("Dòng {line} của file danh sách không đọc được. Sửa dòng đó rồi mở lại trang này. EasyKey vẫn dùng danh sách trước đó."),
            &format!("Line {line} of the list file cannot be read. Fix it and open this page again. EasyKey keeps using the list from before."),
        ),
        WordsError::Io(_) => localized(
            settings,
            "Không đọc hoặc ghi được file danh sách.",
            "The list file could not be read or written.",
        ),
    }
}

/// Show the word lists of the Words page.
pub fn apply_words_to_window<S: SettingsStore>(ui: &SettingsWindow, shell: &ShellState<S>) {
    let settings = shell.settings.borrow();
    let words = shell.words.borrow();
    let vi = !settings.in_english();
    ui.set_word_count(count_text(words.entries().len(), vi, "từ", "word").into());
    ui.set_learned_count(count_text(words.learned().len(), vi, "từ", "word").into());
    ui.set_word_items(shared_string_model(
        words.entries().iter().map(|entry| entry.word.clone()),
    ));
    ui.set_word_notes(shared_string_model(
        words
            .entries()
            .iter()
            .map(|entry| rule_name(entry.rule, vi).to_owned()),
    ));
    ui.set_learned_items(shared_string_model(
        words.learned().iter().map(|(word, _)| word.clone()),
    ));
    ui.set_learned_notes(shared_string_model(
        words
            .learned()
            .iter()
            .map(|(_, times)| count_text(*times as usize, vi, "lần", "time")),
    ));
    let problem = words.problem().map(|error| words_message(&settings, error));
    ui.set_word_problem(problem.unwrap_or_default().into());
}

/// Words that were just put in the list are meant to be used.
fn use_own_words(ui: &SettingsWindow, shell: &ShellState<impl SettingsStore + 'static>) {
    if shell.settings.borrow().private_words {
        return;
    }
    shell.settings.borrow_mut().private_words = true;
    shell.save_and_publish();
    ui.set_private_words(true);
}

/// A file with words was read. A list that has some already is not touched
/// before the person has said how.
pub fn offer_word_file(
    ui: &SettingsWindow,
    shell: &ShellState<impl SettingsStore + 'static>,
    bytes: &[u8],
) {
    let Some(file) = words::read_file(bytes) else {
        let message = localized(
            &shell.settings.borrow(),
            "File này không có từ nào. Mỗi dòng cần có một từ",
            "This file has no words. Each line has to hold one word",
        );
        ui.set_word_file_status(message.into());
        return;
    };
    let count = shell.words.borrow().entries().len();
    if count == 0 {
        put_word_file(ui, shell, file, false);
        return;
    }
    let settings = shell.settings.borrow();
    let mut question = localized(
        &settings,
        &format!(
            "File có {} từ, danh sách đang có {count} từ.",
            file.entries.len()
        ),
        &format!(
            "The file has {} words and your list has {count}.",
            file.entries.len()
        ),
    );
    question.push_str(&unread_lines(&settings, file.unread, " ", "."));
    question.push_str(&localized(
        &settings,
        " Khi thêm vào, từ đã có giữ cách cũ.",
        " Adding keeps the words you already have as they are.",
    ));
    shell.word_file.replace(Some(file));
    ui.set_word_file_question(question.into());
}

fn unread_lines(settings: &Settings, count: usize, before: &str, after: &str) -> String {
    if count == 0 {
        return String::new();
    }
    let text = localized(
        settings,
        &format!("{count} dòng không đọc được"),
        &format!("{} could not be read", count_text(count, false, "", "line")),
    );
    format!("{before}{text}{after}")
}

fn put_word_file(
    ui: &SettingsWindow,
    shell: &ShellState<impl SettingsStore + 'static>,
    file: words::WordFile,
    replace: bool,
) {
    let total = file.entries.len();
    let result = shell.words.borrow_mut().put(file.entries, replace);
    let message = {
        let settings = shell.settings.borrow();
        match &result {
            Err(error) => words_message(&settings, error),
            Ok(added) => {
                let mut message = localized(
                    &settings,
                    &format!("Đã nạp {added} từ"),
                    &format!("{} added", count_text(*added, false, "", "word")),
                );
                if total > *added {
                    let known = total - added;
                    message.push_str(&localized(
                        &settings,
                        &format!(", {known} từ đã có sẵn"),
                        &format!(", {known} were there already"),
                    ));
                }
                message + &unread_lines(&settings, file.unread, ", ", "")
            }
        }
    };
    ui.set_word_file_status(message.into());
    if result.is_ok() {
        shell.publish_words();
        use_own_words(ui, shell);
    }
    apply_words_to_window(ui, shell);
}

/// The own words as a file, and how many there are.
pub fn words_to_save(shell: &ShellState<impl SettingsStore>) -> (String, usize) {
    let words = shell.words.borrow();
    (words::write_file(words.entries()), words.entries().len())
}

fn wire_words<S: SettingsStore + 'static>(ui: &SettingsWindow, shell: &Rc<ShellState<S>>) {
    // Run `change`, then show the lists and any error, and tell the engines.
    let change = {
        let shell = shell.clone();
        let weak = ui.as_weak();
        Rc::new(
            move |change: &dyn Fn(&mut WordStore) -> Result<(), WordsError>| {
                let result = change(&mut shell.words.borrow_mut());
                if result.is_ok() {
                    shell.publish_words();
                }
                if let Some(ui) = weak.upgrade() {
                    let error = result
                        .as_ref()
                        .err()
                        .map(|error| words_message(&shell.settings.borrow(), error));
                    ui.set_word_error(error.unwrap_or_default().into());
                    apply_words_to_window(&ui, &shell);
                }
                result.is_ok()
            },
        )
    };
    ui.on_word_add({
        let change = change.clone();
        let weak = ui.as_weak();
        let shell = shell.clone();
        move |word, kind| {
            let rule = if kind == 1 {
                WordRule::Vi
            } else {
                WordRule::Keep
            };
            let first = kind != 2 && shell.words.borrow().entries().is_empty();
            let added = change(&|words| match kind {
                2 => words.learn(&word),
                _ => words.add(&word, rule),
            });
            if let (true, true, Some(ui)) = (added, kind != 2, weak.upgrade()) {
                ui.set_word_highlight(word.trim().to_lowercase().into());
                if first {
                    use_own_words(&ui, &shell);
                }
            }
        }
    });
    ui.on_word_remove({
        let change = change.clone();
        move |word| {
            change(&|words| words.remove(&word));
        }
    });
    ui.on_learned_remove({
        let change = change.clone();
        move |word| {
            change(&|words| words.forget(&word));
        }
    });
    ui.on_reload_words(move || {
        change(&|words| {
            words.reload();
            Ok(())
        });
    });
    ui.on_word_restored({
        let shell = shell.clone();
        let weak = ui.as_weak();
        move |word| {
            shell.remember_restored(&word);
            if let Some(ui) = weak.upgrade() {
                apply_words_to_window(&ui, &shell);
            }
        }
    });
    ui.on_word_file_answered({
        let shell = shell.clone();
        let weak = ui.as_weak();
        move |replace| {
            if let (Some(file), Some(ui)) = (shell.word_file.take(), weak.upgrade()) {
                put_word_file(&ui, &shell, file, replace);
            }
        }
    });
    ui.on_open_word_folder({
        let shell = shell.clone();
        move || {
            let folder = shell.words.borrow().folder().map(|f| f.to_path_buf());
            let Some(folder) = folder else { return };
            let _ = std::fs::create_dir_all(&folder);
            #[cfg(windows)]
            let _ = std::process::Command::new("explorer").arg(folder).spawn();
        }
    });
    apply_words_to_window(ui, shell);
}

fn localized(settings: &Settings, vi: &str, en: &str) -> String {
    if settings.in_english() {
        en.to_owned()
    } else {
        vi.to_owned()
    }
}

fn count_text(count: usize, vi: bool, vi_unit: &str, en_unit: &str) -> String {
    if vi {
        format!("{count} {vi_unit}")
    } else if count == 1 {
        format!("{count} {en_unit}")
    } else {
        format!("{count} {en_unit}s")
    }
}

fn key_names(keys: &str) -> slint::ModelRc<slint::SharedString> {
    let keys: Vec<slint::SharedString> = keys
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(Into::into)
        .collect();
    slint::ModelRc::new(slint::VecModel::from(keys))
}

/// Take the keys chosen in the capture window, or say why not. No keys at
/// all is a choice for converting only.
pub fn put_keys(settings: &mut Settings, for_convert: bool, text: &str) -> Option<String> {
    let text = text.trim();
    let chord = hook::SwitchChord::parse(text);
    let other = if for_convert {
        &settings.switch_keys
    } else {
        &settings.convert_keys
    };
    if chord.is_some() && chord == hook::SwitchChord::parse(other) {
        return Some(localized(
            settings,
            "EasyKey đang dùng tổ hợp này cho việc khác.",
            "EasyKey uses these keys for something else.",
        ));
    }
    match chord {
        Some(chord) if for_convert && chord.vk == 0 => Some(localized(
            settings,
            "Thêm một phím chữ, ví dụ Ctrl + Alt + U.",
            "Add a letter, such as Ctrl + Alt + U.",
        )),
        Some(chord) if for_convert => {
            settings.convert_keys = chord.to_string();
            None
        }
        Some(chord) => {
            settings.switch_keys = chord.to_string();
            None
        }
        None if for_convert && text.is_empty() => {
            settings.convert_keys.clear();
            None
        }
        None => Some(localized(
            settings,
            "EasyKey không dùng được tổ hợp này. Thử Alt + Z hoặc Ctrl + Shift.",
            "EasyKey cannot use these keys. Try Alt + Z or Ctrl + Shift.",
        )),
    }
}

/// The switch keys one by one, for the key caps next to "Change".
pub fn switch_key_names(settings: &Settings) -> slint::ModelRc<slint::SharedString> {
    key_names(&settings.switch_keys)
}

pub fn apply_settings_to_window(ui: &SettingsWindow, settings: &Settings) {
    ui.set_switch_keys(switch_key_names(settings));
    ui.set_convert_keys(key_names(&settings.convert_keys));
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

    ui.set_smart_typing(settings.smart_typing);
    ui.set_esc_restore(settings.esc_restore);
    ui.set_correct_previous(settings.correct_previous);
    ui.set_private_words(settings.private_words);
    ui.set_learn_corrections(settings.learn_corrections);
    ui.set_shortcuts_enabled(settings.shortcuts_enabled);
    ui.set_match_shortcut_case(settings.match_shortcut_case);
    ui.set_shortcuts_in_english(settings.shortcuts_in_english);
    ui.set_quick_typing(settings.quick_typing);
    ui.set_first_consonants(settings.first_consonants);
    ui.set_last_consonants(settings.last_consonants);
    ui.set_sentence_caps(settings.sentence_caps);
    ui.set_per_app_mode(settings.per_app_mode);
    ui.set_switch_notice(settings.switch_notice);
    ui.set_sounds(settings.sounds);
    ui.set_start_with_windows(settings.start_with_windows);
    ui.set_run_as_admin(settings.run_as_admin);
    ui.set_warn_other_ime(settings.warn_other_ime);
    ui.set_choose_keyboard(settings.choose_keyboard);
    ui.set_tray_icon(settings.tray_icon);
    ui.set_auto_update(settings.auto_update);
    ui.set_install_updates(settings.install_updates);
    ui.set_modern_marks(settings.modern_marks);
    ui.set_free_mark(settings.free_mark);
    ui.set_combining_marks(settings.combining_marks);
    ui.set_only_two_modes(settings.only_two_modes);

    ui.set_ui_language(match settings.ui_language {
        UiLanguage::Windows => 0,
        UiLanguage::Vietnamese => 1,
        UiLanguage::English => 2,
    });
    ui.set_color_mode(match settings.color_mode {
        ColorMode::Windows => 0,
        ColorMode::Light => 1,
        ColorMode::Dark => 2,
    });
    ui.set_material(look::shown(settings));
    let seasons = look::seasons_now();
    ui.set_season(!seasons.is_empty());
    ui.set_two_seasons(seasons.len() > 1);
    ui.set_legacy_imported(settings.imported.is_some());

    let english = settings.in_english();
    let vi = !english;
    ui.set_shortcut_count(count_text(settings.shortcuts.len(), vi, "mục", "item").into());
    ui.set_game_count(count_text(settings.game_mode_apps.len(), vi, "game", "game").into());
    ui.set_off_count(count_text(settings.off_apps.len(), vi, "ứng dụng", "app").into());
    ui.set_off_items(shared_string_model(settings.off_apps.iter().cloned()));
    ui.set_shortcut_items(shared_string_model(
        settings
            .shortcuts
            .iter()
            .map(|entry| shortcut_display(&entry.trigger, &entry.replacement)),
    ));
    let pairs: Vec<ListPair> = settings
        .shortcuts
        .iter()
        .map(|entry| ListPair {
            short: entry.trigger.as_str().into(),
            full: entry.replacement.as_str().into(),
        })
        .collect();
    ui.set_shortcut_pairs(slint::ModelRc::new(slint::VecModel::from(pairs)));
    ui.set_game_items(shared_string_model(settings.game_mode_apps.iter().cloned()));
    ui.set_encoding(match settings.encoding {
        Encoding::Unicode => 0,
        Encoding::Tcvn3 => 1,
        Encoding::VniWindows => 2,
    });

    ui.global::<Lang>().set_english(english);
    look::dress(ui, settings);
    #[cfg(windows)]
    look::show_desktop(ui, ui.get_frame().smooth);
}

pub fn mode_from_index(index: i32) -> Mode {
    match index {
        1 => Mode::Mixed,
        2 => Mode::English,
        _ => Mode::Vietnamese,
    }
}

/// The new version that a click installs now, or nothing.
pub fn installable_version(ui: &SettingsWindow) -> slint::SharedString {
    let news = ui.get_new_version();
    if news.problem.is_empty() {
        news.version
    } else {
        slint::SharedString::default()
    }
}

/// The panel by the tray icon shows what the window shows.
pub fn apply_to_panel(panel: &TrayWindow, ui: &SettingsWindow, settings: &Settings) {
    let english = settings.in_english();
    panel.global::<Lang>().set_english(english);
    look::dress(panel, settings);
    panel.set_only_two_modes(settings.only_two_modes);
    panel.set_mode(ui.get_mode());
    panel.set_note(ui.get_typing_note());
    panel.set_method(notice::method_text(settings).into());
    panel.set_switch_keys(ui.get_switch_keys());
    panel.set_new_version(ui.get_new_version());
    panel.set_app_version(ui.get_app_version());
    panel.set_update_status(ui.get_update_status());
}

#[cfg(windows)]
pub fn windows_dark_mode() -> Option<bool> {
    // Windows stores the app light-theme choice as a DWORD. Absence means dark.
    use windows_sys::Win32::System::Registry::*;
    let subkey: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut key: HKEY = std::ptr::null_mut();
    let open = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut key) };
    if open != 0 {
        return None;
    }
    let mut kind = 0u32;
    let mut data = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    let read = unsafe {
        RegQueryValueExW(
            key,
            value.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if read != 0 || kind != REG_DWORD {
        None
    } else {
        Some(data == 0)
    }
}

#[cfg(not(windows))]
pub fn windows_dark_mode() -> Option<bool> {
    None
}

#[cfg(windows)]
pub fn windows_reduced_motion() -> bool {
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
    if ok == 0 {
        false
    } else {
        enabled == 0
    }
}

#[cfg(not(windows))]
pub fn windows_reduced_motion() -> bool {
    false
}

pub fn apply_windows_motion_preference<C: ComponentHandle>(ui: &C) -> bool
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    let reduced = windows_reduced_motion();
    ui.global::<Motion>().set_reduced(reduced);
    reduced
}

pub fn sync_motion_preference_if_changed<C: ComponentHandle>(
    ui: &C,
    last: &mut bool,
    reduced: bool,
) -> bool
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    if *last == reduced {
        return false;
    }
    *last = reduced;
    ui.global::<Motion>().set_reduced(reduced);
    true
}

pub fn watch_windows_motion_preference<C: ComponentHandle + 'static>(ui: &C) -> slint::Timer
where
    for<'a> Motion<'a>: slint::Global<'a, C>,
{
    let weak = ui.as_weak();
    let mut last = windows_reduced_motion();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(500),
        move || {
            let reduced = windows_reduced_motion();
            if let Some(ui) = weak.upgrade() {
                sync_motion_preference_if_changed(&ui, &mut last, reduced);
            } else {
                last = reduced;
            }
        },
    );
    timer
}

/// The file in which EasyKey Legacy keeps its settings for EasyKey.
pub fn legacy_file() -> Option<String> {
    #[cfg(windows)]
    {
        easykey_install::win::user::legacy_settings()
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string(std::env::var_os("EASYKEY_LEGACY_FILE")?).ok()
    }
}

/// Adds or takes away the link on the desktop. Says whether it is there.
pub fn put_on_desktop(wanted: bool) -> bool {
    #[cfg(windows)]
    {
        use easykey_install::win::user;
        let shell = std::env::current_exe().ok().filter(|_| wanted);
        if let Err(error) = user::set_on_desktop(shell.as_deref()) {
            tracing::warn!(%error, "the link on the desktop was not changed");
        }
        user::is_on_desktop()
    }
    #[cfg(not(windows))]
    {
        wanted
    }
}

/// Puts the other Vietnamese and English keyboards of Windows away, or brings
/// them back. Says whether EasyKey is to stay alone.
pub fn keep_only_easykey(wanted: bool) -> bool {
    #[cfg(windows)]
    {
        use easykey_install::win::user;
        if let Err(error) = user::keep_only_easykey(wanted) {
            tracing::warn!(%error, "the keyboards of Windows were not changed");
        }
        // The one in use may be gone.
        if wanted && user::selected_keyboard().is_none() {
            let _ = user::select_keyboard(false);
        }
        user::keeps_only_easykey()
    }
    #[cfg(not(windows))]
    {
        wanted
    }
}

/// Opens an address in the browser, or a page of Windows Settings.
fn open_address(address: &'static str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/c", "start", "", address])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = address;
}

fn app_list(settings: &mut Settings, off: bool) -> &mut Vec<String> {
    if off {
        &mut settings.off_apps
    } else {
        &mut settings.game_mode_apps
    }
}

/// The window at the size that its look and its page ask for.
fn fit(ui: &SettingsWindow) {
    let weak = ui.as_weak();
    // Several things change at once, and the layout is known after that.
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.window().set_size(if ui.get_classic() {
            slint::LogicalSize::new(ui.get_wanted_width(), ui.get_wanted_height())
        } else {
            slint::LogicalSize::new(440.0, 528.0)
        });
    });
}

pub fn wire_settings_window<S: SettingsStore + 'static>(
    ui: &SettingsWindow,
    shell: Rc<ShellState<S>>,
) {
    wire_words(ui, &shell);
    {
        let weak = ui.as_weak();
        ui.on_fit(move || {
            if let Some(ui) = weak.upgrade() {
                fit(&ui);
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_use_here(move |wanted| {
            shell.change_for_front(|settings, front| {
                let wanted = match wanted {
                    1 => AppUse::Game,
                    2 => AppUse::Off,
                    _ => AppUse::Typing,
                };
                if let Some(app) = front {
                    settings.set_use_in(app, wanted);
                }
            });
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                apply_front_to_window(&ui, &shell);
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_bool_setting_changed(move |key, value| {
            // Windows has to agree first; see `system_win`.
            if key == "run_as_admin" {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_admin_start_changed(value);
                }
                return;
            }
            if key == "install_updates" && value {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_install_updates_wanted();
                }
                return;
            }
            // The link itself is the setting.
            if key == "only_easykey" {
                if let Some(ui) = weak.upgrade() {
                    ui.set_only_easykey(keep_only_easykey(value));
                }
                return;
            }
            if key == "on_desktop" {
                if let Some(ui) = weak.upgrade() {
                    ui.set_on_desktop(put_on_desktop(value));
                }
                return;
            }
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "smart_typing" => settings.smart_typing = value,
                    "esc_restore" => settings.esc_restore = value,
                    "correct_previous" => settings.correct_previous = value,
                    "private_words" => settings.private_words = value,
                    "learn_corrections" => settings.learn_corrections = value,
                    "shortcuts_enabled" => settings.shortcuts_enabled = value,
                    "match_shortcut_case" => settings.match_shortcut_case = value,
                    "shortcuts_in_english" => settings.shortcuts_in_english = value,
                    "quick_typing" => settings.quick_typing = value,
                    "first_consonants" => settings.first_consonants = value,
                    "last_consonants" => settings.last_consonants = value,
                    "sentence_caps" => settings.sentence_caps = value,
                    "per_app_mode" => {
                        settings.per_app_mode = value;
                        if !value {
                            settings.default_mode = settings.mode;
                            settings.default_encoding = settings.encoding;
                        }
                    }
                    "switch_notice" => settings.switch_notice = value,
                    "sounds" => settings.sounds = value,
                    "start_with_windows" => settings.start_with_windows = value,
                    "warn_other_ime" => settings.warn_other_ime = value,
                    "choose_keyboard" => settings.choose_keyboard = value,
                    "tray_icon" => settings.tray_icon = value,
                    "auto_update" => settings.auto_update = value,
                    "install_updates" => settings.install_updates = value,
                    "modern_marks" => settings.modern_marks = value,
                    "free_mark" => settings.free_mark = value,
                    "combining_marks" => settings.combining_marks = value,
                    "only_two_modes" => {
                        settings.only_two_modes = value;
                        settings.drop_mixed_mode();
                    }
                    _ => {
                        tracing::warn!(key = %key, "unknown boolean setting key");
                        return;
                    }
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_int_setting_changed(move |key, value| {
            {
                let mut settings = shell.settings.borrow_mut();
                match key.as_str() {
                    "mode" => {
                        let mode = mode_from_index(value);
                        settings.choose_default_mode(shell.front.borrow().as_ref(), mode);
                    }
                    "input_method" => {
                        settings.input_method = match value {
                            1 => InputMethod::Vni,
                            2 => InputMethod::SimpleTelex,
                            _ => InputMethod::Telex,
                        };
                    }
                    "encoding" | "encoding_here" => {
                        let encoding = match value {
                            1 => Encoding::Tcvn3,
                            2 => Encoding::VniWindows,
                            _ => Encoding::Unicode,
                        };
                        let front = shell.front.borrow();
                        if key == "encoding" {
                            settings.choose_default_encoding(front.as_ref(), encoding);
                        } else {
                            settings.choose_encoding(front.as_ref(), encoding);
                        }
                    }
                    "ui_language" => {
                        settings.ui_language = match value {
                            1 => UiLanguage::Vietnamese,
                            2 => UiLanguage::English,
                            _ => UiLanguage::Windows,
                        };
                    }
                    "color_mode" => {
                        settings.color_mode = match value {
                            1 => ColorMode::Light,
                            2 => ColorMode::Dark,
                            _ => ColorMode::Windows,
                        };
                    }
                    "material" => look::choose(&mut settings, value),
                    _ => {
                        tracing::warn!(key = %key, "unknown integer setting key");
                        return;
                    }
                }
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                apply_words_to_window(&ui, &shell);
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_add(move |trigger, replacement| {
            if let Some(ui) = weak.upgrade() {
                put_shortcut(&ui, &shell, None, &trigger, &replacement);
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_edit(move |old, trigger, replacement| {
            if let Some(ui) = weak.upgrade() {
                put_shortcut(&ui, &shell, Some(&old), &trigger, &replacement);
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_file_answered(move |replace| {
            let read = shell.shortcut_file.take();
            if let Some(ui) = weak.upgrade() {
                put_shortcut_file(&ui, &shell, read, replace);
            }
        });
    }
    ui.on_list_found(|item, query| {
        item.to_lowercase()
            .contains(query.trim().to_lowercase().as_str())
    });
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_shortcut_remove(move |raw| {
            let removed = {
                let mut settings = shell.settings.borrow_mut();
                settings
                    .shortcuts
                    .iter()
                    .position(|entry| {
                        shortcut_display(&entry.trigger, &entry.replacement) == raw.as_str()
                    })
                    .map(|index| settings.shortcuts.remove(index))
                    .is_some()
            };
            if !removed {
                return;
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_shortcut_error("".into());
                if ui.get_shortcut_highlight() == raw {
                    ui.set_shortcut_highlight("".into());
                }
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_app_add(move |raw, off| {
            let Some(ui) = weak.upgrade() else { return };
            let name = raw.trim().to_owned();
            let problem = {
                let settings = shell.settings.borrow();
                let mut listed = settings.game_mode_apps.iter().chain(&settings.off_apps);
                if name.is_empty() || name.len() > 260 {
                    Some(localized(
                        &settings,
                        "Nhập tên hoặc đường dẫn exe.",
                        "Enter an exe name or path.",
                    ))
                } else if listed.any(|entry| entry.eq_ignore_ascii_case(&name)) {
                    Some(localized(
                        &settings,
                        "Ứng dụng này đã có trong danh sách game hoặc danh sách tắt.",
                        "This app is already on the list of games or of apps turned off.",
                    ))
                } else {
                    None
                }
            };
            if let Some(problem) = problem {
                ui.set_app_error(problem.into());
                return;
            }
            let mut candidate = shell.settings.borrow().clone();
            app_list(&mut candidate, off).push(name.clone());
            if let Err(err) = shell.save_candidate(candidate) {
                tracing::error!(error = %err, "settings save failed");
                ui.set_app_error(settings_error_message(&shell.settings.borrow(), &err).into());
                return;
            }
            apply_settings_to_window(&ui, &shell.settings.borrow());
            ui.set_app_error("".into());
            ui.set_app_highlight(name.into());
            ui.invoke_settings_applied();
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_app_remove(move |raw, off| {
            {
                let mut settings = shell.settings.borrow_mut();
                let list = app_list(&mut settings, off);
                let Some(index) = list.iter().position(|entry| entry == raw.as_str()) else {
                    return;
                };
                list.remove(index);
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.set_app_error("".into());
                if ui.get_app_highlight() == raw {
                    ui.set_app_highlight("".into());
                }
                ui.invoke_settings_applied();
            }
        });
    }
    // "Typing", where the red lines are switched. For an address Windows does
    // not know it shows its first page.
    ui.on_open_spelling(|| open_address("ms-settings:typing"));
    ui.on_open_portal(|| open_address("https://app.cino.work/easykey"));
    ui.on_open_download(|| open_address("https://github.com/iamcino/EasyKey/releases/latest"));
    ui.on_open_github(|| open_address("https://github.com/iamcino/EasyKey"));
    ui.on_open_gitlab(|| open_address("https://gitlab.com/cino-group/easykey"));
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_preview_legacy(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let settings = shell.settings.borrow();
            let english = settings.in_english();
            let plan = legacy_file().and_then(|file| legacy_import::plan(&file, &settings));
            ui.set_legacy_same(plan.as_ref().is_some_and(|plan| plan.is_empty()));
            ui.set_legacy_preview(
                plan.map(|plan| plan.preview(english))
                    .unwrap_or_default()
                    .into(),
            );
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_import_legacy(move |undo| {
            let next = {
                let settings = shell.settings.borrow();
                if undo {
                    Some(legacy_import::undone(&settings))
                } else {
                    legacy_file()
                        .and_then(|file| legacy_import::plan(&file, &settings))
                        .map(|plan| plan.settings)
                }
            };
            let Some(next) = next else {
                return;
            };
            if let Err(err) = shell.save_candidate(next) {
                tracing::error!(error = %err, "settings save failed");
                return;
            }
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
    {
        let shell = shell.clone();
        let weak = ui.as_weak();
        ui.on_reset_settings(move || {
            {
                let mut settings = shell.settings.borrow_mut();
                let shortcuts = settings.shortcuts.clone();
                *settings = Settings::default();
                settings.shortcuts = shortcuts;
            }
            shell.save_and_publish();
            if let Some(ui) = weak.upgrade() {
                apply_settings_to_window(&ui, &shell.settings.borrow());
                ui.invoke_settings_applied();
            }
        });
    }
}

pub fn apply_theme_to_component<C: ComponentHandle + 'static>(ui: &C, settings: &Settings)
where
    for<'a> Lang<'a>: slint::Global<'a, C>,
    for<'a> Theme<'a>: slint::Global<'a, C>,
    for<'a> Material<'a>: slint::Global<'a, C>,
    for<'a> Logo<'a>: slint::Global<'a, C>,
{
    ui.global::<Lang>().set_english(settings.in_english());
    look::dress(ui, settings);
}

pub fn apply_settings_to_onboarding(ui: &OnboardingWindow, settings: &Settings) {
    ui.set_switch_keys(switch_key_names(settings));
    ui.set_input_method(match settings.input_method {
        InputMethod::Telex => 0,
        InputMethod::Vni => 1,
        InputMethod::SimpleTelex => 2,
    });
    ui.set_ui_language(settings.in_english().into());
    ui.set_tray_icon(settings.tray_icon);
    ui.global::<Lang>().set_english(settings.in_english());
    look::dress(ui, settings);
    #[cfg(windows)]
    look::show_desktop(ui, ui.get_frame().smooth);
}

#[cfg(windows)]
pub fn frame_config_for_theme(
    radius: f32,
    minimize: bool,
    resizable: bool,
) -> cino_ui::windows::FrameConfig {
    cino_ui::windows::FrameConfig {
        radius: radius as i32,
        corners: cino_ui::windows::CornerMode::Auto,
        minimize,
        maximize: false,
        resizable,
        ..Default::default()
    }
}

#[cfg(windows)]
pub fn bind_frame_for<C: ComponentHandle + 'static>(
    ui: &C,
    minimize: bool,
    resizable: bool,
    set_frame: impl Fn(&C, WindowFrame) + 'static,
) -> slint::Timer
where
    for<'a> Theme<'a>: slint::Global<'a, C>,
{
    let config = frame_config_for_theme(ui.global::<Theme>().get_r_window(), minimize, resizable);
    cino_ui::windows::bind_frame(ui, config, move |ui, config, state| {
        set_frame(
            ui,
            WindowFrame {
                native: state.native,
                active: state.active,
                maximized: state.maximized,
                resizable: config.resizable,
                minimize: config.minimize,
                maximize: config.maximize,
                radius: config.radius as f32,
                caption_height: config.caption_height as f32,
                button_width: config.button_width as f32,
                button_height: config.button_height as f32,
                hover_hit: state.hover_hit,
                pressed_hit: state.pressed_hit,
                smooth: state.smooth,
            },
        );
    })
}

#[cfg(windows)]
pub fn bind_native_frame(ui: &SettingsWindow) -> slint::Timer {
    let config = cino_ui::windows::FrameConfig {
        radius: ui.global::<Theme>().get_r_window() as i32,
        corners: cino_ui::windows::CornerMode::Auto,
        minimize: true,
        maximize: false,
        // As in app.slint.
        caption_height: 36,
        ..Default::default()
    };
    cino_ui::windows::bind_frame(ui, config, |ui, config, state| {
        ui.set_frame(WindowFrame {
            native: state.native,
            active: state.active,
            maximized: state.maximized,
            resizable: config.resizable,
            minimize: config.minimize,
            maximize: config.maximize,
            radius: config.radius as f32,
            caption_height: config.caption_height as f32,
            button_width: config.button_width as f32,
            button_height: config.button_height as f32,
            hover_hit: state.hover_hit,
            pressed_hit: state.pressed_hit,
            smooth: state.smooth,
        });
        look::show_desktop(ui, state.smooth);
    })
}

#[cfg(windows)]
pub fn bind_onboarding_native_frame(ui: &OnboardingWindow) -> slint::Timer {
    let config = frame_config_for_theme(ui.global::<Theme>().get_r_window(), false, false);
    cino_ui::windows::bind_frame(ui, config, |ui, config, state| {
        ui.set_frame(WindowFrame {
            native: state.native,
            active: state.active,
            maximized: state.maximized,
            resizable: config.resizable,
            minimize: config.minimize,
            maximize: config.maximize,
            radius: config.radius as f32,
            caption_height: config.caption_height as f32,
            button_width: config.button_width as f32,
            button_height: config.button_height as f32,
            hover_hit: state.hover_hit,
            pressed_hit: state.pressed_hit,
            smooth: state.smooth,
        });
        look::show_desktop(ui, state.smooth);
    })
}

/// The timers of a window that stays around when it is closed. They rest
/// while it is hidden: next to the clock EasyKey must cost nothing.
#[cfg(windows)]
pub struct WindowTimers {
    timers: Vec<slint::Timer>,
    until_hidden: slint::Timer,
}

#[cfg(windows)]
impl WindowTimers {
    pub fn new<C: ComponentHandle + 'static>(ui: &C, timers: Vec<slint::Timer>) -> Rc<Self> {
        use slint::winit_030::{EventResult, WinitWindowAccessor};
        let this = Rc::new(WindowTimers {
            timers,
            until_hidden: slint::Timer::default(),
        });
        let (weak, window) = (Rc::downgrade(&this), ui.as_weak());
        this.until_hidden.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_secs(1),
            move || {
                let hidden = window.upgrade().is_none_or(|ui| !is_shown(ui.window()));
                if let (true, Some(this)) = (hidden, weak.upgrade()) {
                    this.timers.iter().for_each(slint::Timer::stop);
                    this.until_hidden.stop();
                }
            },
        );
        // Windows sends a window events as soon as it is shown again.
        let weak = Rc::downgrade(&this);
        ui.window().on_winit_window_event(move |window, _| {
            if let Some(this) = weak.upgrade() {
                if !this.until_hidden.running() && is_shown(window) {
                    this.timers.iter().for_each(slint::Timer::restart);
                    this.until_hidden.restart();
                }
            }
            EventResult::Propagate
        });
        this
    }
}

#[cfg(windows)]
fn is_shown(window: &slint::Window) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    cino_ui::window::win32_handle(window)
        .is_some_and(|handle| unsafe { IsWindowVisible(handle as _) } != 0)
}

pub fn wire_window_chrome(ui: &SettingsWindow) {
    let weak = ui.as_weak();
    ui.on_drag_window(move || {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::drag(ui.window());
        }
    });
    let weak = ui.as_weak();
    ui.on_resize_window(move |edge| {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::resize(ui.window(), edge);
        }
    });
    let weak = ui.as_weak();
    ui.on_minimize_window(move || {
        if let Some(ui) = weak.upgrade() {
            cino_ui::window::minimize(ui.window());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{settings_error_message, short_name, ShellState};
    use crate::settings::{
        MemorySettingsStore, Mode, Settings, SettingsError, SettingsStore, ShortcutEntry,
        UiLanguage, MAX_SETTINGS_BYTES, MAX_SHORTCUTS,
    };
    use crate::words::WordStore;
    use std::rc::Rc;

    #[test]
    fn the_name_of_an_app_is_short() {
        for (title, name) in [
            ("Google Chrome", "Google Chrome"),
            ("Paint - A Program to Draw and to Change Pictures", "Paint"),
            ("7-Zip File Manager", "7-Zip File Manager"),
            ("Paint: a program to draw", "Paint"),
            (" - ", "-"),
            ("Trình quản lý cửa sổ của máy tính", "Trình quản lý cửa sổ…"),
            (
                "Mộttêndàikhôngcókhoảngtrắngnàocả",
                "Mộttêndàikhôngcókhoảngtr…",
            ),
        ] {
            assert_eq!(short_name(title), name);
        }
    }

    #[test]
    fn failed_load_never_overwrites_stored_settings_on_save_and_publish() {
        let store = Rc::new(MemorySettingsStore::new());
        let original = Settings {
            mode: Mode::English,
            shortcuts: vec![ShortcutEntry {
                trigger: "ko".into(),
                replacement: "không".into(),
            }],
            ..Settings::default()
        };
        store.save(&original).unwrap();
        store.set_fail_load(true);

        let shell = ShellState::load_detached(store.clone(), WordStore::in_memory());
        assert!(shell.settings_load_failed());
        assert_eq!(*shell.settings.borrow(), Settings::default());

        // Store becomes readable again, user toggles a setting: must not overwrite original.
        store.set_fail_load(false);
        shell.settings.borrow_mut().mode = Mode::Mixed;
        shell.save_and_publish();

        assert_eq!(store.load().unwrap().settings, original);
    }

    #[test]
    fn settings_error_messages_cover_vi_and_en() {
        let vi = Settings {
            ui_language: UiLanguage::Vietnamese,
            ..Settings::default()
        };
        let en = Settings {
            ui_language: UiLanguage::English,
            ..Settings::default()
        };
        let errors = [
            SettingsError::TooManyShortcuts {
                count: MAX_SHORTCUTS + 1,
                max: MAX_SHORTCUTS,
            },
            SettingsError::TooLarge {
                bytes: MAX_SETTINGS_BYTES + 2,
                max: MAX_SETTINGS_BYTES,
            },
            SettingsError::LoadFailed,
            SettingsError::Registry {
                operation: "write-value",
                code: 5,
            },
        ];
        for err in &errors {
            let vi_msg = settings_error_message(&vi, err);
            let en_msg = settings_error_message(&en, err);
            assert!(!vi_msg.is_empty());
            assert!(!en_msg.is_empty());
            assert_ne!(vi_msg, en_msg);
        }
    }
}
