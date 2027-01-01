//! Password verdict for the hook path (spec.md section 3.10).
//!
//! The Win32 check in [`crate::hook::is_password_control`] only sees
//! controls that own a window. Browsers, WPF and Electron draw their
//! fields inside one window, so their password state comes from UI
//! Automation, which is a cross-process call and cannot run inside the
//! low-level hook callback. A worker thread asks it and stores the
//! answer here; the callback only reads the answer.
//!
//! While an answer is on its way the gate says raw (fail-safe). The
//! wait is capped, so an app that never answers keeps typing.
//!
//! Clean-room: written from `docs/spec.md` section 3.10. 1.x source was
//! not opened.

/// Longest time a missing answer may hold typing raw. The keys typed
/// meanwhile get their marks once the answer is here.
pub const PENDING_CAP_MS: u64 = 1500;
/// The same for a window that has answered before: it will again, and until
/// then the keys may go into a password.
pub const PENDING_CAP_KNOWN_MS: u64 = 10_500;
/// The same after Enter or a move that the app tells of: mostly the field is
/// the one from before, and a chat must not lose the marks of a short message
/// to the next Enter. The price: behind an app that hangs, a password that
/// Enter leads to is kept raw for this long only. The app is still asked, and
/// its answer counts whenever it comes.
pub const DOUBT_CAP_MS: u64 = 300;
/// Some apps tell of moves at each key, as their suggestions change. So many
/// in this time put the answer in doubt, until the next Enter, Tab or click.
const TOLD_TIMES: u32 = 3;
const TOLD_WITHIN_MS: u64 = 2000;
/// How long to ask again an app that is too busy to answer.
const BUSY_WAIT_MS: u64 = 1000;
const BUSY_WAIT_KNOWN_MS: u64 = 10_000;
/// How long the field from before may still be named as the focused one. A
/// busy browser names it for a while after Tab. After this it is the
/// answer: not every Tab or click goes to another field.
const SAME_FIELD_WAIT_MS: u64 = 200;
const SAME_FIELD_WAIT_SLOW_MS: u64 = 1000;
/// Tab nearly always goes to another field, so the one from before is
/// believed later than after a click.
const SAME_FIELD_WAIT_TAB_MS: u64 = 800;
const SAME_FIELD_WAIT_TAB_SLOW_MS: u64 = 3000;
/// Another field counts only once the app has kept to it for this long after
/// Tab. A busy browser first tells of a move that it owed from before the Tab,
/// and only then of the one to a password field.
const STEADY_MS: u64 = 400;
const STEADY_SLOW_MS: u64 = 1000;
/// And how often it must have said so: on a slow computer that takes longer.
const SAME_FIELD_TIMES: u32 = 10;
/// An app builds its automation tree on the first question and may
/// answer with the page instead of the field, so ask again.
const RETRIES: u32 = 3;

/// What else the hook has to know about the focused element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Text,
    /// Puts the rest of a known address after the caret.
    Completes,
    /// Files on the desktop or in a folder: letters look for a name and
    /// Backspace goes to the folder before.
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Password,
    NotPassword,
    /// The app gave no usable answer (no UI Automation, timed out).
    Unavailable,
}

/// What the app said when asked for its focused element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Busy,
    Failed,
    Field {
        is_password: bool,
        is_edit: bool,
        /// This may be the field from before: it is the one the last answer
        /// was about, or the app has not told of a move since.
        maybe_old: bool,
        /// This app has not named a field before.
        first_contact: bool,
    },
}

/// The question a [`Reply`] is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// How often before, and how long ago first.
    pub attempt: u32,
    pub for_ms: u64,
    /// A key or click may have moved the focus since the last answer.
    pub waiting: bool,
    /// The window has answered before.
    pub known: bool,
    /// The app was slow to answer just now, or the computer is busy.
    pub slow: bool,
    /// The key was Tab.
    pub tab: bool,
    /// For how long it has named this field, with no move in between.
    pub steady_ms: u64,
}

/// Had the computer little left to give, going by how much of the time of all
/// processors was idle? Then an app may tell of a move long after it was made,
/// even if it answers at once.
pub fn is_computer_busy(idle: u64, all: u64) -> bool {
    all > 0 && idle < all / 4
}

/// The answer to take from `reply`, or `None` to ask again.
pub fn judge(reply: Reply, asked: Asked) -> Option<Answer> {
    let ask_again = match reply {
        Reply::Busy if asked.known => asked.for_ms < BUSY_WAIT_KNOWN_MS,
        Reply::Busy => asked.for_ms < BUSY_WAIT_MS,
        Reply::Failed => asked.attempt < RETRIES,
        Reply::Field {
            is_password,
            is_edit,
            maybe_old,
            first_contact,
        } => {
            let wait = match (asked.tab, asked.slow) {
                (false, false) => SAME_FIELD_WAIT_MS,
                (false, true) => SAME_FIELD_WAIT_SLOW_MS,
                (true, false) => SAME_FIELD_WAIT_TAB_MS,
                (true, true) => SAME_FIELD_WAIT_TAB_SLOW_MS,
            };
            // A page says so itself until it has found its field.
            let maybe_old = maybe_old || (asked.tab && !is_password && !is_edit);
            let too_soon = asked.for_ms < wait || asked.attempt < SAME_FIELD_TIMES;
            let steady = if asked.slow {
                STEADY_SLOW_MS
            } else {
                STEADY_MS
            };
            (asked.waiting && maybe_old && too_soon)
                || (asked.waiting && asked.tab && !is_password && asked.steady_ms < steady)
                || (first_contact
                    && !is_password
                    && !is_edit
                    && (asked.attempt < RETRIES
                        || asked.slow && asked.for_ms < SAME_FIELD_WAIT_TAB_SLOW_MS))
        }
    };
    if ask_again {
        return None;
    }
    Some(match reply {
        Reply::Busy | Reply::Failed => Answer::Unavailable,
        Reply::Field {
            is_password: true, ..
        } => Answer::Password,
        Reply::Field { .. } => Answer::NotPassword,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Pending {
        since_ms: u64,
        /// See [`PasswordGate::doubt`].
        doubt: bool,
    },
    Known(Answer),
}

/// Latest answer for the focused element. Each time the focus may have
/// moved the generation goes up, and answers to older questions are
/// dropped.
#[derive(Clone, Copy, Debug)]
pub struct PasswordGate {
    generation: u32,
    window: usize,
    /// The window that last gave a usable answer.
    answers: usize,
    state: State,
    /// Since when moves are counted that led to a doubt, and how many.
    told: (u64, u32),
}

impl Default for PasswordGate {
    fn default() -> Self {
        PasswordGate {
            generation: 0,
            window: 0,
            answers: 0,
            state: State::Known(Answer::Unavailable),
            told: (0, 0),
        }
    }
}

impl PasswordGate {
    /// The focus may have moved: forget the answer and return the
    /// generation the next probe must quote.
    pub fn invalidate(&mut self, now_ms: u64) -> u32 {
        self.generation = self.generation.wrapping_add(1);
        self.state = State::Pending {
            since_ms: now_ms,
            doubt: false,
        };
        self.told = (0, 0);
        self.generation
    }

    /// The field may be another one now, and mostly is not: Enter went to the
    /// app, or the app has `told` of a move in `window`. A password field stays
    /// one until the answer, and an app that gives none is not waited for. A
    /// doubt that has run out without an answer may begin anew.
    pub fn doubt(&mut self, now_ms: u64, window: usize, told: bool) {
        if !told {
            self.told = (0, 0);
        }
        let asks = match self.state {
            State::Known(Answer::NotPassword) => true,
            State::Known(Answer::Unavailable) => told && self.knows(window),
            State::Known(Answer::Password) => false,
            State::Pending { since_ms, doubt } => {
                doubt && now_ms.saturating_sub(since_ms) >= DOUBT_CAP_MS
            }
        };
        if asks && told {
            if now_ms.saturating_sub(self.told.0) >= TOLD_WITHIN_MS {
                self.told = (now_ms, 0);
            }
            if self.told.1 == TOLD_TIMES {
                return;
            }
            self.told.1 += 1;
        }
        if asks {
            self.generation = self.generation.wrapping_add(1);
            self.state = State::Pending {
                since_ms: now_ms,
                doubt: true,
            };
        }
    }

    /// Is the answer missing only since [`Self::doubt`]?
    pub fn is_in_doubt(&self) -> bool {
        matches!(self.state, State::Pending { doubt: true, .. })
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Since when the answer is missing.
    pub fn waiting_since(&self) -> Option<u64> {
        match self.state {
            State::Pending { since_ms, .. } => Some(since_ms),
            State::Known(_) => None,
        }
    }

    /// Store a probe result for `window`. Stale generations are ignored,
    /// and an app too busy to answer does not take back what it said.
    pub fn resolve(&mut self, generation: u32, window: usize, answer: Answer) -> bool {
        let known = self.window == window && !self.is_waiting();
        if generation != self.generation || (known && answer == Answer::Unavailable) {
            return false;
        }
        self.window = window;
        if answer != Answer::Unavailable {
            self.answers = window;
        }
        self.state = State::Known(answer);
        true
    }

    /// True when `window` has the focus but the stored answer, or the one in
    /// doubt, belongs to another window, so a new probe is due.
    pub fn is_stale_for(&self, window: usize) -> bool {
        (self.is_in_doubt() || !self.is_waiting()) && self.window != window
    }

    /// Raw only because the answer is not here yet?
    pub fn is_waiting(&self) -> bool {
        matches!(self.state, State::Pending { .. })
    }

    /// `window` belongs to a browser. It will answer, however long it takes
    /// for the first time.
    pub fn will_answer(&mut self, window: usize) {
        self.answers = window;
    }

    /// Has `window` answered before?
    pub fn knows(&self, window: usize) -> bool {
        window != 0 && self.answers == window
    }

    /// Must this keystroke into `window` stay raw?
    pub fn holds_raw(&self, now_ms: u64, window: usize) -> bool {
        let cap = if self.is_in_doubt() {
            DOUBT_CAP_MS
        } else if self.knows(window) {
            PENDING_CAP_KNOWN_MS
        } else {
            PENDING_CAP_MS
        };
        match self.state {
            State::Known(answer) => answer == Answer::Password,
            State::Pending { since_ms, .. } => now_ms.saturating_sub(since_ms) < cap,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(attempt: u32, waiting: bool, for_ms: u64, known: bool) -> Asked {
        Asked {
            attempt,
            for_ms,
            waiting,
            known,
            slow: false,
            tab: false,
            steady_ms: 0,
        }
    }

    #[test]
    fn password_answer_holds_raw_until_focus_moves() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(1_000);
        assert!(gate.resolve(g, 7, Answer::Password));
        assert!(
            gate.holds_raw(1_000_000, 7),
            "a known password never expires"
        );
        let g = gate.invalidate(2_000_000);
        assert!(gate.resolve(g, 7, Answer::NotPassword));
        assert!(!gate.holds_raw(2_000_000, 7));
    }

    #[test]
    fn enter_and_a_move_put_an_answer_in_doubt() {
        let mut gate = PasswordGate::default();
        // No answer at all: an app that never gave one types normally.
        gate.doubt(500, 7, false);
        gate.doubt(500, 7, true);
        assert!(!gate.is_waiting());
        gate.will_answer(7);
        gate.doubt(500, 7, false);
        assert!(!gate.is_waiting());
        gate.doubt(500, 7, true);
        assert!(gate.is_in_doubt() && gate.holds_raw(500, 7));

        let g = gate.invalidate(1_000);
        assert!(!gate.is_in_doubt());
        // Still asked about after a click: that takes more than one look.
        gate.doubt(1_001, 7, true);
        assert!(!gate.is_in_doubt() && gate.generation() == g);
        assert!(gate.resolve(g, 7, Answer::NotPassword));
        for told in [false, true] {
            let old = gate.generation();
            gate.doubt(2_000, 7, told);
            assert!(gate.holds_raw(2_000, 7) && gate.is_in_doubt());
            assert!(!gate.resolve(old, 7, Answer::NotPassword), "asked before");
            assert!(gate.resolve(gate.generation(), 7, Answer::NotPassword));
            assert!(!gate.holds_raw(2_020, 7));
        }
        // What is known to be a password does not run out with the wait.
        gate.doubt(3_000, 7, true);
        gate.resolve(gate.generation(), 7, Answer::Password);
        gate.doubt(4_000, 7, true);
        assert!(!gate.is_waiting() && gate.holds_raw(1_000_000, 7));
    }

    #[test]
    fn a_doubt_does_not_last_but_its_answer_still_counts() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        gate.resolve(g, 7, Answer::NotPassword);
        gate.doubt(1_000, 7, false);
        let g = gate.generation();
        assert!(gate.knows(7) && gate.holds_raw(1_000 + DOUBT_CAP_MS - 1, 7));
        assert!(!gate.holds_raw(1_000 + DOUBT_CAP_MS, 7));
        // Another window is not the one in doubt.
        assert!(gate.is_stale_for(8) && !gate.is_stale_for(7));
        assert!(gate.resolve(g, 7, Answer::Password));
        assert!(gate.holds_raw(9_000, 7));

        // The page was busy, and only now moves on to the password.
        let g = gate.invalidate(10_000);
        gate.resolve(g, 7, Answer::NotPassword);
        gate.doubt(11_000, 7, false);
        gate.doubt(11_100, 7, true);
        assert!(!gate.holds_raw(11_000 + DOUBT_CAP_MS, 7), "one doubt");
        gate.doubt(12_000, 7, true);
        assert!(gate.holds_raw(12_000, 7));
    }

    #[test]
    fn an_app_that_tells_of_moves_all_the_time_is_doubted_now_and_then() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        gate.resolve(g, 7, Answer::NotPassword);
        // One doubt, answered at once. Did it come to one?
        let doubted = |gate: &mut PasswordGate, now_ms, told| {
            gate.doubt(now_ms, 7, told);
            let doubted = gate.is_in_doubt();
            gate.resolve(gate.generation(), 7, Answer::NotPassword);
            doubted
        };
        let typed = |from: u64| (0..20).map(move |key| from + key * 100);
        let times = typed(10_000).filter(|now| doubted(&mut gate, *now, true));
        assert_eq!(times.count(), 3);
        // Enter, and then the page moves on step by step to the password.
        assert!(doubted(&mut gate, 11_950, false));
        for now in [11_960, 11_970, 11_980] {
            assert!(doubted(&mut gate, now, true));
        }
        assert!(!doubted(&mut gate, 11_990, true));
        assert!(doubted(&mut gate, 14_000, true));
    }

    #[test]
    fn missing_answer_is_raw_first_and_then_gives_way() {
        let mut gate = PasswordGate::default();
        gate.invalidate(1_000);
        assert!(gate.holds_raw(1_000, 7));
        assert!(gate.holds_raw(1_000 + PENDING_CAP_MS - 1, 7));
        assert!(gate.is_waiting());
        assert!(!gate.holds_raw(1_000 + PENDING_CAP_MS, 7));
    }

    #[test]
    fn a_busy_app_is_asked_again_before_it_counts_as_silent() {
        assert_eq!(judge(Reply::Busy, asked(0, true, 150, false)), None);
        assert_eq!(judge(Reply::Busy, asked(6, true, 999, false)), None);
        assert_eq!(
            judge(Reply::Busy, asked(7, true, 1000, false)),
            Some(Answer::Unavailable)
        );
        assert_eq!(judge(Reply::Failed, asked(0, true, 5, false)), None);
        assert_eq!(
            judge(Reply::Failed, asked(3, true, 5, false)),
            Some(Answer::Unavailable)
        );
    }

    #[test]
    fn the_field_from_before_is_not_believed_right_after_tab() {
        let field = |is_password, maybe_old| Reply::Field {
            is_password,
            is_edit: true,
            maybe_old,
            first_contact: false,
        };
        assert_eq!(judge(field(false, true), asked(0, true, 15, false)), None);
        assert_eq!(judge(field(true, true), asked(0, true, 15, false)), None);
        assert_eq!(
            judge(field(true, false), asked(1, true, 35, false)),
            Some(Answer::Password)
        );
        assert_eq!(judge(field(false, true), asked(3, true, 400, false)), None);
        let slow = Asked {
            slow: true,
            ..asked(20, true, 999, true)
        };
        assert_eq!(judge(field(false, true), slow), None);
        for (slow, wait) in [(false, 800), (true, 3000)] {
            let after = |for_ms| Asked {
                slow,
                tab: true,
                steady_ms: for_ms,
                ..asked(50, true, for_ms, true)
            };
            assert_eq!(judge(field(false, true), after(wait - 1)), None);
            assert_eq!(
                judge(field(false, true), after(wait)),
                Some(Answer::NotPassword)
            );
        }
        // The click stayed in the field, or nothing moved at all.
        assert_eq!(
            judge(field(false, true), asked(10, true, 200, false)),
            Some(Answer::NotPassword)
        );
        assert_eq!(
            judge(field(false, true), asked(0, false, 0, false)),
            Some(Answer::NotPassword)
        );
    }

    #[test]
    fn after_tab_another_field_must_last() {
        let field = |is_password| Reply::Field {
            is_password,
            is_edit: true,
            maybe_old: false,
            first_contact: false,
        };
        let after = |slow, steady_ms| Asked {
            slow,
            tab: true,
            steady_ms,
            ..asked(2, true, 5_000, true)
        };
        assert_eq!(judge(field(false), after(false, 399)), None);
        assert_eq!(judge(field(false), after(true, 999)), None);
        for asked in [after(false, 400), after(true, 1000)] {
            assert_eq!(judge(field(false), asked), Some(Answer::NotPassword));
        }
        // A password is safe to believe at once.
        assert_eq!(judge(field(true), after(true, 0)), Some(Answer::Password));
    }

    #[test]
    fn a_computer_without_idle_time_is_busy() {
        assert!(is_computer_busy(0, 800));
        assert!(is_computer_busy(199, 800));
        assert!(!is_computer_busy(200, 800));
        assert!(!is_computer_busy(800, 800));
        assert!(!is_computer_busy(0, 0), "not measured yet");
    }

    #[test]
    fn an_app_asked_for_the_first_time_may_name_the_page() {
        let page = Reply::Field {
            is_password: false,
            is_edit: false,
            maybe_old: false,
            first_contact: true,
        };
        assert_eq!(judge(page, asked(2, false, 120, false)), None);
        assert_eq!(
            judge(page, asked(3, false, 180, false)),
            Some(Answer::NotPassword)
        );
    }

    #[test]
    fn a_page_that_has_not_found_its_field_is_asked_again() {
        let page = |first_contact| Reply::Field {
            is_password: false,
            is_edit: false,
            maybe_old: false,
            first_contact,
        };
        let after_tab = |slow, for_ms| Asked {
            slow,
            tab: true,
            steady_ms: for_ms,
            ..asked(50, true, for_ms, true)
        };
        for (slow, wait) in [(false, 800), (true, 3000)] {
            assert_eq!(judge(page(false), after_tab(slow, wait - 1)), None);
            assert_eq!(
                judge(page(false), after_tab(slow, wait)),
                Some(Answer::NotPassword)
            );
        }
        // The first question to a browser on a busy computer.
        let first = |for_ms| Asked {
            slow: true,
            ..asked(50, true, for_ms, true)
        };
        assert_eq!(judge(page(true), first(2_999)), None);
        assert_eq!(judge(page(true), first(3_000)), Some(Answer::NotPassword));
    }

    #[test]
    fn a_browser_is_waited_for_from_the_start() {
        let mut gate = PasswordGate::default();
        gate.will_answer(7);
        gate.invalidate(0);
        assert!(gate.holds_raw(PENDING_CAP_MS, 7));
        assert!(!gate.holds_raw(PENDING_CAP_KNOWN_MS, 7));
    }

    #[test]
    fn a_window_that_answered_before_is_waited_for() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        assert!(!gate.holds_raw(PENDING_CAP_MS, 7));
        gate.resolve(g, 7, Answer::NotPassword);
        gate.invalidate(0);
        assert!(gate.holds_raw(PENDING_CAP_MS, 7));
        assert!(!gate.holds_raw(PENDING_CAP_MS, 8), "another window");
        assert!(!gate.holds_raw(PENDING_CAP_KNOWN_MS, 7));
        assert_eq!(judge(Reply::Busy, asked(30, true, 9_999, true)), None);
        assert_eq!(
            judge(Reply::Busy, asked(30, true, 10_000, true)),
            Some(Answer::Unavailable)
        );
    }

    #[test]
    fn a_busy_app_does_not_take_back_its_answer() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        assert_eq!(gate.waiting_since(), Some(0));
        gate.resolve(g, 7, Answer::Password);
        assert_eq!(gate.waiting_since(), None);
        assert!(!gate.resolve(g, 7, Answer::Unavailable));
        assert!(gate.holds_raw(5, 7));
    }

    #[test]
    fn late_answer_for_the_previous_field_is_ignored() {
        let mut gate = PasswordGate::default();
        let old = gate.invalidate(0);
        let new = gate.invalidate(10);
        assert!(!gate.resolve(old, 7, Answer::NotPassword));
        assert!(gate.holds_raw(20, 7), "still waiting for the new field");
        assert!(gate.resolve(new, 7, Answer::Password));
        assert!(gate.holds_raw(20, 7));
    }

    #[test]
    fn window_change_makes_a_known_answer_stale() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        assert!(!gate.is_stale_for(8), "a probe is already running");
        gate.resolve(g, 7, Answer::NotPassword);
        assert!(!gate.is_stale_for(7));
        assert!(gate.is_stale_for(8));
    }

    #[test]
    fn app_without_automation_composes() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        gate.resolve(g, 7, Answer::Unavailable);
        assert!(!gate.holds_raw(0, 7));
    }
}
