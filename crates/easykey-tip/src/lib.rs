//! EasyKey 2.0 TIP shell.
//!
//! COM server + language profile (`com`, Windows only).
//! composition: engine `Edit`s mapped onto one TSF composition range.
//! panic boundary + kill switch: every FFI entry runs inside
//! `guard`, a panic becomes pass-through, never crosses into the host
//! (R-PERF-2); `PassThrough`/`bad_versions` read at activation (R-UPD-4).
//! IPC schema (`ipc`).
//! Clean-room: written from docs/ + corpus only; 1.x source not opened.

#[cfg(windows)]
mod com;
#[cfg(windows)]
pub use com::{CLSID_TIP, PROFILE_EN, PROFILE_VI};
pub mod ipc;

use easykey_engine::private::PrivateWords;
use easykey_engine::{
    convert_code_table, CodeTable, Context, Engine, Key, Method, Mode, Revision, Surface,
};

use std::sync::Arc;

pub const TIP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DISPLAY_NAME: &str = "EasyKey";
pub const LANGID_VI_VN: u16 = 0x042A;
pub const LANGID_EN_US: u16 = 0x0409;

/// Run `f` behind the panic boundary. On panic return `fallback`
/// (pass-through at every FFI entry) and latch the session dead so a
/// faulting TIP never keeps eating keys in the host process.
pub fn guard<T>(dead: &mut bool, fallback: T, f: impl FnOnce() -> T) -> T {
    if *dead {
        return fallback;
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            *dead = true;
            fallback
        }
    }
}

/// The DLL that apps load to get to the one at `path`. On ARM64 that is a
/// small one beside it, which hands x64 apps the x64 build and all others
/// the ARM64 build (`tools/package.py`).
pub fn entry_dll(path: &str) -> String {
    let stem = path.strip_suffix(".dll").unwrap_or(path);
    let entry = ["-arm64", "-x64"]
        .iter()
        .find_map(|build| stem.strip_suffix(build));
    entry.map_or_else(|| path.to_owned(), |stem| format!("{stem}.dll"))
}

/// Kill-switch decision read at activation (R-UPD-4): explicit
/// PassThrough flag, or this version listed in bad_versions.
pub fn kill_switch_active(pass_through_flag: bool, bad_versions: &[String]) -> bool {
    pass_through_flag || bad_versions.iter().any(|v| v == TIP_VERSION)
}

/// Does the host label this field as a secret (TSF input scopes)?
/// `IS_PASSWORD`, the numeric password and the three PIN scopes.
pub fn is_password_scope(scopes: &[i32]) -> bool {
    const IS_PASSWORD: i32 = 31;
    const NUMERIC_PASSWORD_TO_ALPHANUMERIC_PIN_SET: std::ops::RangeInclusive<i32> = 63..=66;
    scopes
        .iter()
        .any(|s| *s == IS_PASSWORD || NUMERIC_PASSWORD_TO_ALPHANUMERIC_PIN_SET.contains(s))
}

/// Is this field for an address or a search, as the address bar of a browser
/// is? It completes what is typed, but not a composition.
pub fn is_address_scope(scopes: &[i32]) -> bool {
    const IS_URL: i32 = 1;
    scopes.contains(&IS_URL)
}

/// Tab was pressed in a browser. The page moves the focus in a process of its
/// own, and until it has told, the browser speaks for the field from before.
/// `for_ms` is the time since then, `idle` and `all` that of all processors.
/// Should the kind of field that the browser tells be believed?
pub fn is_told_after_tab(for_ms: u64, idle: u64, all: u64) -> bool {
    const WAIT_MS: u64 = 100;
    const WAIT_BUSY_MS: u64 = 1000;
    let busy = idle < all / 4;
    for_ms >= if busy { WAIT_BUSY_MS } else { WAIT_MS }
}

/// The text since a host fell behind.
struct Late {
    /// As the host types it, without marks.
    typed: String,
    /// The finished words of it as they belong there.
    finished: String,
}

/// One composition session: feeds keys to the engine and tracks the
/// visible composition text so the COM layer can SetText the range.
pub struct Session {
    engine: Engine,
    ctx: Context,
    visible: String,
    /// What the document shows of this word while no composition holds it:
    /// the host typed the keys itself, or ended the composition.
    loose: Option<String>,
    /// What stood before the caret when the engine began and knew nothing.
    before: String,
    pub dead: bool,
    pub pass_through: bool,
    /// Setting "Auto-raw in password fields" (default on).
    pub raw_password: bool,
    /// The user's own words, hashed.
    words: Arc<PrivateWords>,
    shortcuts: Arc<Vec<(String, String)>>,
    learn: bool,
    restored: Option<String>,
    /// What Backspace took away just now: a busy host may still show it.
    gone: String,
    /// Backspace was the last key.
    going: bool,
    late: Option<Late>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionAction {
    /// Key not eaten; host receives it untouched.
    PassThrough,
    /// Composition range must now show this text (still composing).
    Update(String),
    /// Composition finished with this final text; end the range.
    Commit(String),
    /// The same, and the committed text just before the range changes too.
    CommitAndRevise(String, Revision),
    /// Backspace took back the boundary after a word, or a key changes the
    /// marks of the word before the caret: compose that word again. `before` is the text that must stand before the caret.
    Reopen { before: String, word: String },
    /// Esc took back the word just finished: change the committed text
    /// before the caret, compose nothing.
    Replace(Revision),
}

/// What the COM layer does with a key, decided before the host may handle it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPlan {
    /// The key is ours; the host never sees it.
    Eat,
    /// Finish the word first ([`Session::finish`]), then the host handles
    /// the key: Enter sends a message, Tab moves on, Ctrl+V pastes.
    FinishThenPass,
    /// Not ours.
    Pass,
}

impl Session {
    pub fn new(ctx: Context, pass_through: bool) -> Self {
        Session {
            engine: Engine::new(ctx),
            ctx,
            visible: String::new(),
            loose: None,
            before: String::new(),
            dead: false,
            pass_through,
            raw_password: true,
            words: Arc::default(),
            shortcuts: Arc::default(),
            learn: false,
            restored: None,
            gone: String::new(),
            going: false,
            late: None,
        }
    }

    pub fn set_words(&mut self, words: Arc<PrivateWords>) {
        if !Arc::ptr_eq(&self.words, &words) {
            self.engine.set_private_words(words.clone());
            self.words = words;
        }
    }

    pub fn set_shortcuts(&mut self, shortcuts: Arc<Vec<(String, String)>>) {
        if !Arc::ptr_eq(&self.shortcuts, &shortcuts) {
            self.engine.set_shortcuts(shortcuts.clone());
            self.shortcuts = shortcuts;
        }
    }

    /// The word the last key took back with Esc, while the user lets
    /// EasyKey remember those.
    pub fn take_restored(&mut self) -> Option<String> {
        self.restored.take()
    }

    pub fn visible(&self) -> &str {
        &self.visible
    }

    /// Apply one shell settings snapshot received over the pipe into
    /// the engine Context. The registry kill switch always wins; a
    /// disabled or pass-through snapshot passes keys through. An
    /// unusable snapshot (bad major, unknown wire value) is refused
    /// whole and leaves the session untouched. Returns applied.
    pub fn apply_settings(&mut self, s: &ipc::SettingsSnapshot, kill_switch: bool) -> bool {
        if !ipc::snapshot_usable(s) {
            return false;
        }
        let method = match s.method.as_str() {
            "telex" => Method::Telex,
            "vni" => Method::Vni,
            "simple-telex" => Method::SimpleTelex,
            _ => return false,
        };
        let mode = match s.mode.as_str() {
            "v" => Mode::V,
            "ev" => Mode::Ev,
            "e" => Mode::E,
            _ => return false,
        };
        let code_table = match s.code_table.as_str() {
            "unicode" => CodeTable::Unicode,
            "tcvn3" => CodeTable::Tcvn3,
            "vni-windows" => CodeTable::VniWindows,
            "unicode-combining" => CodeTable::UnicodeCombining,
            _ => return false,
        };
        self.ctx = Context {
            method,
            mode,
            surface: Surface::Tsf,
            free_mark: s.free_mark,
            smart_typing: s.smart_typing,
            modern_marks: s.modern_marks,
            password: self.ctx.password,
            code_table,
            shortcuts_in_english: s.shortcuts_in_english,
            dictionary: true,
            correct_previous: s.correct_previous,
            esc_restore: s.esc_restore,
            quick_typing: s.quick_typing,
            first_consonants: s.first_consonants,
            last_consonants: s.last_consonants,
            sentence_caps: s.sentence_caps,
            match_shortcut_case: s.match_shortcut_case,
        };
        self.learn = s.learn_corrections;
        self.engine.set_context(self.ctx);
        self.pass_through = kill_switch || !s.enabled || s.pass_through;
        self.raw_password = s.raw_password;
        true
    }

    /// Forget the current word. The host ended the composition or the
    /// caret went elsewhere; text already in the document stays there.
    pub fn reset(&mut self) {
        self.engine = Engine::new(self.ctx);
        self.engine.set_private_words(self.words.clone());
        self.engine.set_shortcuts(self.shortcuts.clone());
        self.visible.clear();
        self.before.clear();
        self.loose = None;
        self.gone.clear();
        self.going = false;
        self.late = None;
    }

    /// Will the next word get the capital of a sentence start?
    pub fn expects_capital(&self) -> bool {
        self.visible.is_empty() && self.engine.expects_capital()
    }

    /// Does the text in front of the caret matter to the next key? For the
    /// capital, or because a word there may get other marks.
    pub fn asks_what_is_before(&self) -> bool {
        self.expects_capital()
            || self.engine.is_new()
                && self.ctx.mode != Mode::E
                && self.ctx.code_table == CodeTable::Unicode
    }

    /// The app has `before` in front of the caret. A click may have moved it
    /// away from where this session typed. With a letter behind it, it stands
    /// inside a word, where a key inserts and changes nothing.
    pub fn caret_is_after(&mut self, before: &str, in_word: bool) {
        if self.expects_capital() && !easykey_engine::starts_sentence(before) {
            let went_back = self.engine.went_back();
            self.reset();
            if went_back {
                self.engine.feed(Key::Back);
            }
        }
        self.before.clear();
        if self.engine.is_new() {
            if self.ctx.code_table == CodeTable::Unicode && !in_word {
                self.engine.caret_is_after(before);
            }
            // What the engine took over is not told twice.
            if self.engine.is_new() {
                self.before.push_str(before);
            }
        }
    }

    pub fn is_loose(&self) -> bool {
        self.loose.is_some() || self.is_late()
    }

    /// Does the host still have to catch up, see [`Session::host_is_late`]?
    pub fn is_late(&self) -> bool {
        self.late.is_some()
    }

    /// `c` changes the word that Backspace went back to, but the app is busy
    /// and shows `seen` before the caret, where letters still stand that are
    /// gone. The host takes the keys itself then, and the marks follow when
    /// it has caught up. False if the caret is somewhere else.
    pub fn host_is_late(&mut self, before: &str, c: char, seen: &str) -> bool {
        let mut stale = before.to_owned();
        let late = self.ctx.code_table == CodeTable::Unicode
            && self.gone.chars().any(|c| {
                stale.push(c);
                seen.ends_with(&stale)
            });
        if late {
            self.late = Some(Late {
                typed: format!("{before}{c}"),
                finished: String::new(),
            });
        }
        late
    }

    /// Keep in mind what Backspace takes away, until the next key but one.
    fn note_gone(&mut self, key: Key) {
        if key == Key::Back {
            if let Some(last) = self.engine.before_caret(1).first() {
                self.gone.insert(0, *last);
            }
            self.going = true;
        } else if !std::mem::take(&mut self.going) {
            self.gone.clear();
        }
    }

    /// A key for a host that is late. Is it ours alone?
    pub fn follow(&mut self, key: Key) -> bool {
        let Some(mut late) = self.late.take() else {
            return false;
        };
        let at_start = self.visible.is_empty();
        let back = key == Key::Back;
        if back && late.typed.pop().is_none() {
            self.reset();
            return false;
        }
        if let Key::Char(c) = key {
            late.typed.push(c);
        }
        let action = if back && at_start && self.engine.reopens().is_none() {
            self.engine.feed(key);
            SessionAction::PassThrough
        } else {
            self.feed_engine(key)
        };
        let replace = |text: &mut String, before: &str, after: &str| {
            let known = text.ends_with(before);
            if known {
                text.truncate(text.len() - before.len());
                text.push_str(after);
            }
            known
        };
        let known = match (&action, key) {
            (SessionAction::Update(_), _) => true,
            (SessionAction::Commit(text), _) => {
                late.finished.push_str(text);
                true
            }
            (SessionAction::CommitAndRevise(text, revision), _) => {
                let known = replace(&mut late.finished, &revision.before, &revision.after);
                late.finished.push_str(text);
                known
            }
            (SessionAction::Reopen { before, .. }, _) => replace(&mut late.finished, before, ""),
            (SessionAction::Replace(revision), _) => {
                replace(&mut late.finished, &revision.before, &revision.after)
            }
            (SessionAction::PassThrough, Key::Char(c)) if at_start => {
                late.finished.push(c);
                true
            }
            (SessionAction::PassThrough, Key::Back) if at_start => late.finished.pop().is_some(),
            (SessionAction::PassThrough, _) => false,
        };
        if known {
            self.late = Some(late);
        } else {
            self.reset();
        }
        known && key == Key::Esc
    }

    /// What stands before the caret once the host has caught up, and what
    /// belongs there.
    pub fn owed(&self) -> Option<(String, String)> {
        let late = self.late.as_ref()?;
        Some((
            late.typed.clone(),
            format!("{}{}", late.finished, self.visible),
        ))
    }

    /// The host has caught up and has the right text.
    pub fn caught_up(&mut self) {
        self.late = None;
        self.let_go();
    }

    /// Has the host ended the composition and typed nothing since?
    pub fn is_let_go(&self) -> bool {
        self.loose.as_deref() == Some(&*convert_code_table(&self.visible, self.ctx.code_table))
    }

    /// The word as the document has it now.
    pub fn shown(&self) -> String {
        match &self.loose {
            Some(text) => text.clone(),
            None => convert_code_table(&self.visible, self.ctx.code_table),
        }
    }

    /// The text that the next composition has to take over.
    pub fn take_loose(&mut self) -> Option<String> {
        self.loose.take()
    }

    /// The host is too busy to say or change anything and types this key
    /// itself. The word is followed all the same, and gets its marks with
    /// the next key that the host has time for.
    pub fn hold(&mut self, key: Key) {
        let shown = self.shown();
        let action = self.feed_engine(key);
        self.host_typed(shown, key, &action);
    }

    /// The host typed `key` after `shown`; `action` was not carried out.
    pub fn host_typed(&mut self, mut shown: String, key: Key, action: &SessionAction) {
        match (key, action) {
            (Key::Char(c), SessionAction::Update(_)) => {
                shown.push(c);
                self.loose = Some(shown);
            }
            _ => self.reset(),
        }
    }

    /// Does this word choose from a list that the page shows meanwhile: a
    /// name after `@`, a channel after `#`, an emoji after `:`, a command
    /// after `/`? Pages look only at finished text, not at a composition.
    /// A name may have more words, and the page may move the focus when it
    /// opens its list: then the text before the caret tells.
    pub fn is_looked_up(&self) -> bool {
        const LONGEST: usize = 40;
        let mut text: Vec<char> = self.before.chars().collect();
        text.extend(self.engine.before_caret(LONGEST));
        let text = &text[text.len().saturating_sub(LONGEST)..];
        // Editors put characters without a width between names and text.
        let is_gap = |c: char| c.is_whitespace() || matches!(c, '\u{200b}' | '\u{feff}');
        let sign = text.iter().enumerate().rposition(|(at, c)| {
            matches!(c, '@' | '#') && (at == 0 || !text[at - 1].is_alphanumeric())
        });
        if let Some(sign) = sign {
            let name = &text[sign + 1..];
            let gaps = name.iter().filter(|c| is_gap(**c)).count();
            let most = if text[sign] == '@' { 2 } else { 0 };
            let opens = name.first().is_none_or(|c| !is_gap(*c));
            if opens && gaps <= most && !name.iter().any(|c| matches!(c, '\r' | '\n')) {
                return true;
            }
        }
        if self.visible.is_empty() {
            return false;
        }
        let before = self.engine.before_word();
        matches!(before.or(self.before.chars().last()), Some(':' | '/'))
    }

    /// `action` only puts `key` after what is `shown`, or takes its last
    /// letter, as the host would do. Then the host does it, and the word is
    /// followed all the same.
    pub fn leave_to_host(&mut self, shown: &str, key: Key, action: &SessionAction) -> bool {
        let without_last = |text: &str| {
            let mut text = text.to_owned();
            text.pop();
            text
        };
        let own = match (key, action) {
            (Key::Char(c), SessionAction::Update(text) | SessionAction::Commit(text)) => {
                text.strip_suffix(c) == Some(shown)
            }
            (Key::Back, SessionAction::Update(text)) => {
                !shown.is_empty() && *text == without_last(shown)
            }
            // The space after a word goes, and the word is the last one again.
            (Key::Back, SessionAction::Reopen { before, word }) => *word == without_last(before),
            _ => false,
        };
        if own {
            self.let_go();
        }
        own
    }

    /// The host ended the composition, but the caret is still at the word.
    pub fn let_go(&mut self) {
        if !self.visible.is_empty() {
            self.loose = Some(self.shown());
        }
    }

    /// `None` is any key that is not text: an arrow, a function key, a
    /// Ctrl, Alt or Win chord.
    pub fn plan(&self, key: Option<Key>) -> KeyPlan {
        if self.pass_through || self.dead {
            return KeyPlan::Pass;
        }
        let composing = !self.visible.is_empty();
        let eat = match key {
            Some(Key::Char(_)) => self.ctx.mode != Mode::E || self.ctx.shortcuts_in_english,
            Some(Key::Back) => composing || self.engine.reopens().is_some(),
            Some(Key::Esc) => self.engine.esc_restores(),
            _ => false,
        };
        match (eat, composing) {
            (true, _) => KeyPlan::Eat,
            (false, true) => KeyPlan::FinishThenPass,
            (false, false) => KeyPlan::Pass,
        }
    }

    /// End the word because the host gets the next key. Enter and Tab are
    /// word breaks; before any other key the word stays as it is shown.
    pub fn finish(&mut self, key: Option<Key>) -> SessionAction {
        let action = match key {
            Some(key @ (Key::Enter | Key::Tab)) => match self.feed_engine(key) {
                SessionAction::Commit(mut text) => {
                    text.pop();
                    SessionAction::Commit(text)
                }
                SessionAction::CommitAndRevise(mut text, revision) => {
                    text.pop();
                    SessionAction::CommitAndRevise(text, revision)
                }
                other => other,
            },
            _ => SessionAction::Commit(self.visible.clone()),
        };
        let action = self.encoded(action);
        self.pass(key);
        action
    }

    /// The host gets this key and no word is in progress. The caret may
    /// move or the text change, so what was typed before says nothing
    /// about the next word, except after a line break or a Backspace.
    pub fn pass(&mut self, key: Option<Key>) {
        match key {
            Some(Key::Enter) => {
                self.reset();
                self.engine.after_line_break();
            }
            Some(Key::Back) if self.visible.is_empty() => {
                self.note_gone(Key::Back);
                self.engine.feed(Key::Back);
            }
            _ => self.reset(),
        }
    }

    /// The action in the user's code table (spec.md 3.7).
    fn encoded(&self, action: SessionAction) -> SessionAction {
        let table = self.ctx.code_table;
        if table == CodeTable::Unicode {
            return action;
        }
        let text = |text: String| convert_code_table(&text, table);
        let revision = |r: Revision| Revision {
            before: text(r.before),
            after: text(r.after),
        };
        match action {
            SessionAction::PassThrough => SessionAction::PassThrough,
            SessionAction::Update(t) => SessionAction::Update(text(t)),
            SessionAction::Commit(t) => SessionAction::Commit(text(t)),
            SessionAction::CommitAndRevise(t, r) => {
                SessionAction::CommitAndRevise(text(t), revision(r))
            }
            SessionAction::Reopen { before, word } => SessionAction::Reopen {
                before: text(before),
                word: text(word),
            },
            SessionAction::Replace(r) => SessionAction::Replace(revision(r)),
        }
    }

    /// One key that [`Session::plan`] gives to the engine.
    pub fn feed(&mut self, key: Key) -> SessionAction {
        let action = self.feed_engine(key);
        self.encoded(action)
    }

    fn feed_engine(&mut self, key: Key) -> SessionAction {
        if self.pass_through || self.dead {
            return SessionAction::PassThrough;
        }
        self.note_gone(key);
        if self.visible.is_empty() {
            match key {
                Key::Back => return self.reopen(),
                Key::Esc => return self.take_back(),
                Key::Char(c) => {
                    if let Some(action) = self.retouch(c) {
                        return action;
                    }
                }
                _ => {}
            }
        }
        let mut dead = self.dead;
        let action = guard(&mut dead, SessionAction::PassThrough, || {
            let mut edit = self.engine.feed(key);
            self.restored = self.engine.take_restored().filter(|_| self.learn);
            // The composition range holds the current word only.
            let revision = self.engine.take_revision();
            if let Some(revision) = &revision {
                edit.replace -= revision.before.chars().count();
                edit.insert.drain(..revision.after.len());
            }
            let keep = self.visible.chars().count().saturating_sub(edit.replace);
            let mut next: String = self.visible.chars().take(keep).collect();
            next.push_str(&edit.insert);
            if edit.commit {
                self.visible.clear();
                match revision {
                    Some(revision) => SessionAction::CommitAndRevise(next, revision),
                    None => SessionAction::Commit(next),
                }
            } else if next.is_empty() && edit.insert.is_empty() && edit.replace == 0 {
                SessionAction::PassThrough
            } else {
                self.visible = next.clone();
                SessionAction::Update(next)
            }
        });
        self.dead = dead;
        if self.dead {
            self.visible.clear();
        }
        action
    }

    fn take_back(&mut self) -> SessionAction {
        let mut dead = self.dead;
        let action = guard(&mut dead, SessionAction::PassThrough, || {
            let Some(revision) = self.engine.takes_back() else {
                return SessionAction::PassThrough;
            };
            self.engine.feed(Key::Esc);
            self.restored = self.engine.take_restored().filter(|_| self.learn);
            SessionAction::Replace(revision)
        });
        self.dead = dead;
        action
    }

    /// `c` changes a mark of the finished word before the caret.
    fn retouch(&mut self, c: char) -> Option<SessionAction> {
        let mut dead = self.dead;
        let action = guard(&mut dead, None, || {
            let (before, word) = self.engine.retouch(c)?;
            self.visible = word.clone();
            Some(SessionAction::Reopen { before, word })
        });
        self.dead = dead;
        action
    }

    fn reopen(&mut self) -> SessionAction {
        let mut dead = self.dead;
        let action = guard(&mut dead, SessionAction::PassThrough, || {
            let Some(before) = self.engine.reopens() else {
                return SessionAction::PassThrough;
            };
            self.engine.feed(Key::Back);
            let mut word = before.clone();
            word.pop();
            self.visible = word.clone();
            SessionAction::Reopen { before, word }
        });
        self.dead = dead;
        action
    }

    /// Fault-injection hook for the acceptance test: the next feed
    /// panics inside the boundary and must degrade to pass-through.
    #[cfg(test)]
    fn feed_panicking(&mut self) -> SessionAction {
        let mut dead = self.dead;
        let a = guard(&mut dead, SessionAction::PassThrough, || {
            panic!("injected TIP fault");
        });
        self.dead = dead;
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(s: &mut Session, text: &str) -> SessionAction {
        let mut last = SessionAction::PassThrough;
        for c in text.chars() {
            last = s.feed(Key::Char(c));
        }
        last
    }

    /// What the page sees after each key, and which keys it types itself.
    fn looked_up(keys: &str) -> Vec<(String, bool)> {
        let mut s = Session::new(Context::default(), false);
        let mut seen = Vec::new();
        for c in keys.chars() {
            let (shown, before) = (s.shown(), s.is_looked_up());
            s.take_loose();
            let action = s.feed(Key::Char(c));
            if before || s.is_looked_up() {
                let own = s.leave_to_host(&shown, Key::Char(c), &action);
                s.let_go();
                seen.push((s.shown(), own));
            }
        }
        seen
    }

    #[test]
    fn a_name_after_an_at_sign_is_never_held_back() {
        let seen = looked_up("chaof @hieeu ");
        let expected = [
            ("@", true),
            ("@h", true),
            ("@hi", true),
            ("@hie", true),
            // Only the mark needs EasyKey.
            ("@hiê", false),
            ("@hiêu", true),
            ("", true),
        ];
        assert_eq!(seen, expected.map(|(text, own)| (text.to_owned(), own)));
        assert_eq!(looked_up(":smile").last().unwrap().0, "smile");
        assert_eq!(looked_up("/play").last().unwrap().0, "play");
        assert!(looked_up("vieetj a@b ").is_empty());
    }

    #[test]
    fn a_name_of_more_words_is_not_held_back_either() {
        let seen = looked_up("@nguyeexn vawn an ddi ");
        let has = |text: &str| seen.iter().any(|(shown, _)| shown == text);
        assert!(has("@nguyễn") && has("văn") && has("an"));
        // Three words are a name, the next one is a sentence.
        assert!(!has("đi") && !has("d"));
        // A channel is one word, and a heading none.
        assert_eq!(looked_up("#chung ta").last().unwrap().0, "");
        assert!(looked_up("chaof ta ").is_empty());
    }

    #[test]
    fn the_text_before_the_caret_tells_of_a_name_too() {
        // The page moved the focus when it opened its list after `@`.
        for (before, names) in [
            ("@", true),
            ("chào @", true),
            ("chào @tu", true),
            ("chào\u{feff}@nguyễn ", true),
            (":", true),
            ("a@", false),
            ("@ ", false),
            ("@an\n", false),
            ("chào ", false),
            ("", false),
        ] {
            let mut s = Session::new(Context::default(), false);
            s.reset();
            assert!(s.asks_what_is_before());
            s.caret_is_after(before, false);
            s.feed(Key::Char('h'));
            assert_eq!(s.is_looked_up(), names, "{before:?}");
        }
    }

    #[test]
    fn compose_gate_tieengs() {
        let mut s = Session::new(Context::default(), false);
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
        // Boundary commits the composed word plus the space.
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiếng ".into())
        );
    }

    #[test]
    fn a_word_before_the_caret_gets_other_marks() {
        let reopened = |before: &str, word: &str| SessionAction::Reopen {
            before: before.into(),
            word: word.into(),
        };
        let mut s = Session::new(Context::default(), false);
        assert!(s.asks_what_is_before());
        s.caret_is_after("Một tiếng", false);
        assert_eq!(s.feed(Key::Char('f')), reopened("tiếng", "tiềng"));
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiềng ".into())
        );
        assert!(!s.asks_what_is_before());
        // A letter that changes no mark starts a word of its own.
        for (before, key) in [("tiếng", 'n'), ("car", 's'), ("tiếng ", 's'), ("", 's')] {
            s.reset();
            s.caret_is_after(before, false);
            assert_eq!(
                s.feed(Key::Char(key)),
                SessionAction::Update(key.into()),
                "{before}"
            );
        }
        // Nor does one inside a word: `tiến|g`.
        s.reset();
        s.caret_is_after("tiến", true);
        assert_eq!(s.feed(Key::Char('x')), SessionAction::Update("x".into()));
        // The caret goes back by a key after the space.
        s.reset();
        type_str(&mut s, "mootj tieengs ");
        s.pass(None);
        assert!(s.asks_what_is_before());
        s.caret_is_after("một tiếng", false);
        assert_eq!(s.feed(Key::Char('f')), reopened("tiếng", "tiềng"));
    }

    #[test]
    fn a_word_goes_on_after_a_backspace_at_its_end() {
        for caps in [false, true] {
            let ctx = Context {
                sentence_caps: caps,
                ..Context::default()
            };
            // What is left before the caret, the keys, and the word then.
            for (left, keys, word) in [
                ("một tiế", "ngf", "tiềng"),
                ("một tiế", "ngs", "tiếng"),
                ("một ti", "eengs", "tiếng"),
                ("em đan", "g", "đang"),
                ("một la", "mf", "làm"),
            ] {
                let mut s = Session::new(ctx, false);
                assert_eq!(s.plan(Some(Key::Back)), KeyPlan::Pass);
                s.pass(Some(Key::Back));
                assert!(s.asks_what_is_before());
                s.caret_is_after(left, false);
                let mut keys = keys.chars();
                let first = s.feed(Key::Char(keys.next().unwrap()));
                assert!(
                    matches!(&first, SessionAction::Reopen { before, .. } if left.ends_with(before)),
                    "{left:?}: {first:?}"
                );
                keys.for_each(|c| drop(s.feed(Key::Char(c))));
                assert_eq!(s.visible(), word, "{left:?}");
            }
            // English text and the middle of a word stay as they are.
            for (left, in_word, key) in
                [("ten", false, 's'), ("tes", false, 't'), ("tiế", true, 'n')]
            {
                let mut s = Session::new(ctx, false);
                s.pass(Some(Key::Back));
                s.caret_is_after(&format!("number {left}"), in_word);
                assert_eq!(s.feed(Key::Char(key)), SessionAction::Update(key.into()));
            }
        }
    }

    #[test]
    fn a_click_into_a_sentence_takes_the_capital_back() {
        let ctx = Context {
            sentence_caps: true,
            ..Default::default()
        };
        for (before, expected) in [
            ("một câu khác ", "gõ"),
            ("Nhưng ", "gõ"),
            ("một hai\n", "Gõ"),
            ("một hai\r", "Gõ"),
            ("Xong rồi. ", "Gõ"),
            ("", "Gõ"),
        ] {
            let mut s = Session::new(ctx, false);
            type_str(&mut s, "mootj hai");
            s.finish(Some(Key::Enter));
            assert!(s.expects_capital());
            s.caret_is_after(before, false);
            assert_eq!(
                type_str(&mut s, "gox"),
                SessionAction::Update(expected.into()),
                "{before:?}"
            );
        }
    }

    #[test]
    fn signs_and_short_forms_around_a_word() {
        let mut s = Session::new(Context::default(), false);
        s.set_shortcuts(
            vec![
                ("ko".to_owned(), "không".to_owned()),
                ("k/c".to_owned(), "khoảng cách".to_owned()),
            ]
            .into(),
        );
        type_str(&mut s, "{ko");
        assert_eq!(
            s.feed(Key::Char('}')),
            SessionAction::Commit("{không}".into())
        );
        // The composition holds "c" only: what is before it changes apart.
        type_str(&mut s, " k/c");
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::CommitAndRevise(
                " ".into(),
                Revision {
                    before: "k/".into(),
                    after: "khoảng cách".into()
                }
            )
        );
    }

    #[test]
    fn windows_is_told_the_dll_for_every_kind_of_app() {
        for (own, entry) in [
            (
                r"C:\EasyKey\2.0.0\easykey-tip.dll",
                r"C:\EasyKey\2.0.0\easykey-tip.dll",
            ),
            (
                r"C:\EasyKey\2.0.0\easykey-tip-arm64.dll",
                r"C:\EasyKey\2.0.0\easykey-tip.dll",
            ),
            (
                r"C:\EasyKey\2.0.0\easykey-tip-x64.dll",
                r"C:\EasyKey\2.0.0\easykey-tip.dll",
            ),
        ] {
            assert_eq!(entry_dll(own), entry);
        }
    }

    #[test]
    fn a_word_let_go_is_told_from_one_the_host_goes_on_typing() {
        let mut s = Session::new(Default::default(), false);
        assert!(!s.is_let_go());
        for c in "vieetj".chars() {
            s.feed(Key::Char(c));
        }
        assert!(!s.is_let_go());
        s.let_go();
        assert!(s.is_let_go());
        s.hold(Key::Char('s'));
        assert!(!s.is_let_go(), "the caret is still at the word");
    }

    /// Types `first`, then `late` while the app still shows `seen`.
    fn typed_late(first: &str, seen: &str, late: &str) -> Option<(String, String)> {
        let mut s = Session::new(Context::default(), false);
        let key = |c| if c == '<' { Key::Back } else { Key::Char(c) };
        for c in first.chars() {
            if s.plan(Some(key(c))) == KeyPlan::Pass {
                s.pass(Some(key(c)));
            } else {
                s.feed(key(c));
            }
        }
        let mut late = late.chars();
        let c = late.next()?;
        let SessionAction::Reopen { before, .. } = s.feed(key(c)) else {
            panic!("no word to go back to");
        };
        if !s.host_is_late(&before, c, seen) {
            return None;
        }
        for c in late {
            assert!(!s.follow(key(c)), "the host types it");
        }
        s.owed()
    }

    #[test]
    fn a_late_host_gets_the_marks_when_it_has_caught_up() {
        for (first, seen, late, typed, right) in [
            ("mootj hai<<<<", "x một h", "s", "mộts", "mốt"),
            ("mootj hai<<<<", "một ", "s", "mộts", "mốt"),
            ("mootj hai<<<<", "một hai", "s ", "mộts ", "mốt "),
            (
                "mootj hai<<<<",
                "một hai",
                "s vieetj ",
                "mộts vieetj ",
                "mốt việt ",
            ),
            ("mootj hai<<<<", "một hai", "s <<", "một", "mố"),
            ("mootj hai<<<<", "một hai", "s  <", "mộts ", "mốt "),
            ("tieengs vieet<<<<<<", "tiếng viêt", "f ", "tiếnf ", "tiền "),
            ("tooi hai ba<<<<<<<", "tôi hai b", "s", "tôis", "tối"),
        ] {
            let owed = typed_late(first, seen, late);
            let want = Some((typed.to_owned(), right.to_owned()));
            assert_eq!(owed, want, "{first:?} {seen:?} {late:?}");
        }
    }

    #[test]
    fn a_caret_somewhere_else_is_no_late_host() {
        for seen in ["", "một", "chào", "một ba", "một hai ba"] {
            assert_eq!(typed_late("mootj hai<<<<", seen, "s"), None, "{seen}");
        }
    }

    #[test]
    fn a_late_host_is_followed_no_further_than_its_text_is_known() {
        assert_eq!(typed_late("mootj hai<<<<", "một hai", "s<<<<<"), None);
    }

    #[test]
    fn keys_the_host_typed_itself_get_their_marks_later() {
        let mut s = Session::new(Context::default(), false);
        for c in "vie".chars() {
            s.hold(Key::Char(c));
        }
        assert!(s.is_loose());
        assert_eq!(s.take_loose().as_deref(), Some("vie"));
        assert_eq!(
            type_str(&mut s, "etj"),
            SessionAction::Update("việt".into())
        );

        // The word ended before the host had time.
        let mut s = Session::new(Context::default(), false);
        s.hold(Key::Char('a'));
        s.hold(Key::Char(' '));
        assert!(!s.is_loose() && s.visible().is_empty());
    }

    #[test]
    fn a_composition_that_the_host_ended_goes_on() {
        let mut s = Session::new(Context::default(), false);
        s.let_go();
        assert!(!s.is_loose(), "no word, nothing to go on with");
        type_str(&mut s, "tieen");
        s.let_go();
        assert_eq!(s.take_loose().as_deref(), Some("tiên"));
        assert_eq!(
            type_str(&mut s, "gs"),
            SessionAction::Update("tiếng".into())
        );
        s.let_go();
        s.reset();
        assert!(!s.is_loose());
    }

    #[test]
    fn the_host_keeps_its_own_keys() {
        let mut s = Session::new(Context::default(), false);
        // No word in progress: only text is ours.
        for key in [
            None,
            Some(Key::Enter),
            Some(Key::Tab),
            Some(Key::Back),
            Some(Key::Esc),
        ] {
            assert_eq!(s.plan(key), KeyPlan::Pass, "{key:?}");
        }
        assert_eq!(s.plan(Some(Key::Char('a'))), KeyPlan::Eat);
        // A word in progress ends first.
        type_str(&mut s, "tieengs");
        for key in [None, Some(Key::Enter), Some(Key::Tab)] {
            assert_eq!(s.plan(key), KeyPlan::FinishThenPass, "{key:?}");
        }
        assert_eq!(s.plan(Some(Key::Back)), KeyPlan::Eat);
        assert_eq!(s.plan(Some(Key::Esc)), KeyPlan::Eat);
        // Esc has nothing to put back in a plain word.
        s.reset();
        type_str(&mut s, "nam");
        assert_eq!(s.plan(Some(Key::Esc)), KeyPlan::FinishThenPass);
    }

    #[test]
    fn english_mode_leaves_every_key_to_the_host() {
        let ctx = Context {
            mode: Mode::E,
            ..Context::default()
        };
        let s = Session::new(ctx, false);
        assert_eq!(s.plan(Some(Key::Char('a'))), KeyPlan::Pass);
    }

    #[test]
    fn enter_settles_the_word_and_leaves_the_line_break_to_the_host() {
        let ctx = Context {
            dictionary: true,
            ..Context::default()
        };
        let mut s = Session::new(ctx, false);
        // Raw while typing, settled at the break.
        type_str(&mut s, "casc");
        assert_eq!(
            s.finish(Some(Key::Enter)),
            SessionAction::Commit("các".into())
        );
        assert_eq!(s.plan(Some(Key::Back)), KeyPlan::Pass);
        // An arrow or Ctrl+V is no word break.
        type_str(&mut s, "casc");
        assert_eq!(s.finish(None), SessionAction::Commit("casc".into()));
        assert_eq!(s.visible(), "");
    }

    #[test]
    fn typing_options_and_shortcuts_arrive_from_the_shell() {
        let mut s = Session::new(Context::default(), false);
        let on = ipc::SettingsSnapshot {
            quick_typing: true,
            first_consonants: true,
            last_consonants: true,
            sentence_caps: true,
            match_shortcut_case: true,
            ..Default::default()
        };
        assert!(s.apply_settings(&on, false));
        s.set_shortcuts(Arc::new(vec![("ko".into(), "không".into())]));
        let mut last = |keys: &str| type_str(&mut s, keys);
        assert_eq!(last("Ko "), SessionAction::Commit("Không ".into()));
        assert_eq!(last("fair "), SessionAction::Commit("phải ".into()));
        assert_eq!(last("cca "), SessionAction::Commit("cha ".into()));
        assert_eq!(last("dag. "), SessionAction::Commit(" ".into()));
        assert_eq!(last("xin "), SessionAction::Commit("Xin ".into()));
        // The table outlives a caret move, and the host's Enter starts a
        // sentence.
        s.pass(None);
        assert_eq!(
            type_str(&mut s, "ko "),
            SessionAction::Commit("không ".into())
        );
        s.pass(Some(Key::Enter));
        assert_eq!(
            type_str(&mut s, "xin "),
            SessionAction::Commit("Xin ".into())
        );
    }

    #[test]
    fn an_old_code_table_applies_to_everything_written() {
        let mut s = Session::new(
            Context {
                code_table: CodeTable::VniWindows,
                ..Context::default()
            },
            false,
        );
        let vni = |text: &str| convert_code_table(text, CodeTable::VniWindows);
        assert_eq!(
            type_str(&mut s, "dduwowngf"),
            SessionAction::Update(vni("đường"))
        );
        assert_eq!(s.feed(Key::Char(' ')), SessionAction::Commit(vni("đường ")));
        assert_eq!(
            s.feed(Key::Back),
            SessionAction::Reopen {
                before: vni("đường "),
                word: vni("đường"),
            }
        );
        assert_eq!(
            s.finish(Some(Key::Enter)),
            SessionAction::Commit(vni("đường"))
        );
    }

    #[test]
    fn esc_right_after_a_word_takes_it_back() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "vieetj ");
        assert_eq!(s.plan(Some(Key::Esc)), KeyPlan::Eat);
        assert_eq!(
            s.feed(Key::Esc),
            SessionAction::Replace(Revision {
                before: "việt ".into(),
                after: "vieetj ".into(),
            })
        );
        // Once, and never for a word that stands as typed.
        assert_eq!(s.plan(Some(Key::Esc)), KeyPlan::Pass);
        type_str(&mut s, "nam ");
        assert_eq!(s.plan(Some(Key::Esc)), KeyPlan::Pass);
    }

    #[test]
    fn backspace_after_a_word_opens_it_again() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tieengs ");
        assert_eq!(s.plan(Some(Key::Back)), KeyPlan::Eat);
        assert_eq!(
            s.feed(Key::Back),
            SessionAction::Reopen {
                before: "tiếng ".into(),
                word: "tiếng".into(),
            }
        );
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiếng ".into())
        );
        // Once only: the next one after other text is the host's.
        type_str(&mut s, " ");
        assert_eq!(s.plan(Some(Key::Back)), KeyPlan::Pass);
        assert_eq!(s.feed(Key::Back), SessionAction::PassThrough);
    }

    #[test]
    fn a_busy_browser_gets_longer_after_tab() {
        assert!(!is_told_after_tab(99, 800, 800));
        assert!(is_told_after_tab(100, 200, 800));
        assert!(!is_told_after_tab(100, 199, 800));
        assert!(!is_told_after_tab(999, 0, 800));
        assert!(is_told_after_tab(1000, 0, 800));
    }

    #[test]
    fn secret_input_scopes_are_recognised() {
        for secret in [31, 63, 64, 65, 66] {
            assert!(is_password_scope(&[0, secret]), "{secret}");
        }
        // Default, user name, private browsing, maps, search.
        for plain in [0, 5, 50, 61, 62] {
            assert!(!is_password_scope(&[plain]), "{plain}");
        }
        assert!(!is_password_scope(&[]));
    }

    #[test]
    fn a_revision_is_split_from_the_composition() {
        let ctx = Context {
            mode: Mode::Ev,
            dictionary: true,
            ..Context::default()
        };
        let mut s = Session::new(ctx, false);
        assert_eq!(type_str(&mut s, "as "), SessionAction::Commit("á ".into()));
        assert_eq!(
            type_str(&mut s, "far "),
            SessionAction::CommitAndRevise(
                "far ".into(),
                Revision {
                    before: "á ".into(),
                    after: "as ".into(),
                }
            )
        );
    }

    #[test]
    fn own_words_survive_a_reset_and_esc_is_reported_only_when_learning() {
        use easykey_engine::private::WordRule;
        let mut s = Session::new(Context::default(), false);
        s.set_words(Arc::new(PrivateWords::from_words(
            [1, 2],
            [("vieets", WordRule::Keep)],
        )));
        s.reset();
        assert_eq!(
            type_str(&mut s, "vieets "),
            SessionAction::Commit("vieets ".into())
        );
        for learn in [false, true] {
            let settings = ipc::SettingsSnapshot {
                learn_corrections: learn,
                ..ipc::SettingsSnapshot::default()
            };
            assert!(s.apply_settings(&settings, false));
            type_str(&mut s, "banr");
            assert_eq!(s.feed(Key::Esc), SessionAction::Update("banr".into()));
            assert_eq!(s.take_restored(), learn.then(|| "banr".to_string()));
            s.reset();
        }
    }

    #[test]
    fn reset_drops_the_old_word() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tieen");
        s.reset();
        assert_eq!(s.visible(), "");
        // The old letters neither come back nor take the new tone.
        assert_eq!(type_str(&mut s, "as"), SessionAction::Update("á".into()));
    }

    #[test]
    fn raw_password_setting_reaches_the_session() {
        let mut s = Session::new(Context::default(), false);
        assert!(s.raw_password, "raw until the shell says otherwise");
        let off = ipc::SettingsSnapshot {
            raw_password: false,
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&off, false));
        assert!(!s.raw_password);
    }

    #[test]
    fn backspace_recomposes() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tieengs");
        let a = s.feed(Key::Back);
        assert!(matches!(a, SessionAction::Update(_)), "{a:?}");
    }

    #[test]
    fn panic_boundary_passes_through_and_latches() {
        let mut s = Session::new(Context::default(), false);
        type_str(&mut s, "tie");
        assert_eq!(s.feed_panicking(), SessionAction::PassThrough);
        assert!(s.dead);
        // Host keeps typing: every later key passes through untouched.
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        assert_eq!(s.feed(Key::Char(' ')), SessionAction::PassThrough);
    }

    #[test]
    fn ipc_snapshot_drives_session_method_and_mode() {
        // Default session is Telex/V; a VNI snapshot must reach the
        // engine: tie61ng1 composes only under VNI.
        let mut s = Session::new(Context::default(), false);
        let vni = ipc::SettingsSnapshot {
            method: "vni".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&vni, false));
        assert_eq!(
            type_str(&mut s, "tie61ng1"),
            SessionAction::Update("tiếng".into())
        );
        assert_eq!(
            s.feed(Key::Char(' ')),
            SessionAction::Commit("tiếng ".into())
        );
        // Live flip to English mode: keys pass literally.
        let english = ipc::SettingsSnapshot {
            mode: "e".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&english, false));
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tieengs".into())
        );
    }

    #[test]
    fn ipc_snapshot_pass_through_and_kill_switch_win() {
        let mut s = Session::new(Context::default(), false);
        let off = ipc::SettingsSnapshot {
            enabled: false,
            ..ipc::SettingsSnapshot::default()
        };
        assert!(s.apply_settings(&off, false));
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        let on = ipc::SettingsSnapshot::default();
        assert!(s.apply_settings(&on, true), "kill switch still applies");
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
        assert!(s.apply_settings(&on, false));
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
    }

    #[test]
    fn ipc_bad_snapshot_refused_whole() {
        let mut s = Session::new(Context::default(), false);
        let bad = ipc::SettingsSnapshot {
            schema_version: "2.0.0".into(),
            method: "vni".into(),
            ..ipc::SettingsSnapshot::default()
        };
        assert!(!s.apply_settings(&bad, false));
        // Still Telex: the refused VNI snapshot changed nothing.
        assert_eq!(
            type_str(&mut s, "tieengs"),
            SessionAction::Update("tiếng".into())
        );
    }

    #[test]
    fn kill_switch_decision() {
        assert!(kill_switch_active(true, &[]));
        assert!(kill_switch_active(false, &[TIP_VERSION.to_string()]));
        assert!(!kill_switch_active(false, &["0.0.1".into()]));
        let mut s = Session::new(Context::default(), true);
        assert_eq!(s.feed(Key::Char('a')), SessionAction::PassThrough);
    }
}
