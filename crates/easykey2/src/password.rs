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
/// How long to ask again an app that is too busy to answer.
const BUSY_WAIT_MS: u64 = 1000;
/// How long the field from before may still be named as the focused one. A
/// busy browser names it for a while after Tab. After this it is the
/// answer: not every Tab or click goes to another field.
const SAME_FIELD_WAIT_MS: u64 = 200;
/// An app builds its automation tree on the first question and may
/// answer with the page instead of the field, so ask again.
const RETRIES: u32 = 3;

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
        /// The element the last answer was about.
        same_as_before: bool,
        /// This app has not named a field before.
        first_contact: bool,
    },
}

/// The answer to take from `reply`, or `None` to ask again. `attempt`
/// counts from 0; `waiting` says that a key or click may have moved the
/// focus since the last answer, `asked_for_ms` how long ago.
pub fn judge(reply: Reply, attempt: u32, waiting: bool, asked_for_ms: u64) -> Option<Answer> {
    let ask_again = match reply {
        Reply::Busy => asked_for_ms < BUSY_WAIT_MS,
        Reply::Failed => attempt < RETRIES,
        Reply::Field {
            is_password,
            is_edit,
            same_as_before,
            first_contact,
        } => {
            (waiting && same_as_before && asked_for_ms < SAME_FIELD_WAIT_MS)
                || (first_contact && !is_password && !is_edit && attempt < RETRIES)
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
    Pending { since_ms: u64 },
    Known(Answer),
}

/// Latest answer for the focused element. Each time the focus may have
/// moved the generation goes up, and answers to older questions are
/// dropped.
#[derive(Clone, Copy, Debug)]
pub struct PasswordGate {
    generation: u32,
    window: usize,
    state: State,
}

impl Default for PasswordGate {
    fn default() -> Self {
        PasswordGate {
            generation: 0,
            window: 0,
            state: State::Known(Answer::Unavailable),
        }
    }
}

impl PasswordGate {
    /// The focus may have moved: forget the answer and return the
    /// generation the next probe must quote.
    pub fn invalidate(&mut self, now_ms: u64) -> u32 {
        self.generation = self.generation.wrapping_add(1);
        self.state = State::Pending { since_ms: now_ms };
        self.generation
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Since when the answer is missing.
    pub fn waiting_since(&self) -> Option<u64> {
        match self.state {
            State::Pending { since_ms } => Some(since_ms),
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
        self.state = State::Known(answer);
        true
    }

    /// True when `window` has the focus but the stored answer belongs to
    /// another window, so a new probe is due.
    pub fn is_stale_for(&self, window: usize) -> bool {
        matches!(self.state, State::Known(_)) && self.window != window
    }

    /// Raw only because the answer is not here yet?
    pub fn is_waiting(&self) -> bool {
        matches!(self.state, State::Pending { .. })
    }

    /// Must this keystroke stay raw?
    pub fn holds_raw(&self, now_ms: u64) -> bool {
        match self.state {
            State::Known(answer) => answer == Answer::Password,
            State::Pending { since_ms } => now_ms.saturating_sub(since_ms) < PENDING_CAP_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_answer_holds_raw_until_focus_moves() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(1_000);
        assert!(gate.resolve(g, 7, Answer::Password));
        assert!(gate.holds_raw(1_000_000), "a known password never expires");
        let g = gate.invalidate(2_000_000);
        assert!(gate.resolve(g, 7, Answer::NotPassword));
        assert!(!gate.holds_raw(2_000_000));
    }

    #[test]
    fn missing_answer_is_raw_first_and_then_gives_way() {
        let mut gate = PasswordGate::default();
        gate.invalidate(1_000);
        assert!(gate.holds_raw(1_000));
        assert!(gate.holds_raw(1_000 + PENDING_CAP_MS - 1));
        assert!(gate.is_waiting());
        assert!(!gate.holds_raw(1_000 + PENDING_CAP_MS));
    }

    #[test]
    fn a_busy_app_is_asked_again_before_it_counts_as_silent() {
        assert_eq!(judge(Reply::Busy, 0, true, 150), None);
        assert_eq!(judge(Reply::Busy, 6, true, 999), None);
        assert_eq!(judge(Reply::Busy, 7, true, 1000), Some(Answer::Unavailable));
        assert_eq!(judge(Reply::Failed, 0, true, 5), None);
        assert_eq!(judge(Reply::Failed, 3, true, 5), Some(Answer::Unavailable));
    }

    #[test]
    fn the_field_from_before_is_not_believed_right_after_tab() {
        let field = |is_password, same_as_before| Reply::Field {
            is_password,
            is_edit: true,
            same_as_before,
            first_contact: false,
        };
        assert_eq!(judge(field(false, true), 0, true, 15), None);
        assert_eq!(judge(field(true, true), 0, true, 15), None);
        assert_eq!(
            judge(field(true, false), 1, true, 35),
            Some(Answer::Password)
        );
        // Tab stayed in the field, or nothing moved at all.
        assert_eq!(
            judge(field(false, true), 9, true, 200),
            Some(Answer::NotPassword)
        );
        assert_eq!(
            judge(field(false, true), 0, false, 0),
            Some(Answer::NotPassword)
        );
    }

    #[test]
    fn an_app_asked_for_the_first_time_may_name_the_page() {
        let page = Reply::Field {
            is_password: false,
            is_edit: false,
            same_as_before: false,
            first_contact: true,
        };
        assert_eq!(judge(page, 2, false, 120), None);
        assert_eq!(judge(page, 3, false, 180), Some(Answer::NotPassword));
    }

    #[test]
    fn a_busy_app_does_not_take_back_its_answer() {
        let mut gate = PasswordGate::default();
        let g = gate.invalidate(0);
        assert_eq!(gate.waiting_since(), Some(0));
        gate.resolve(g, 7, Answer::Password);
        assert_eq!(gate.waiting_since(), None);
        assert!(!gate.resolve(g, 7, Answer::Unavailable));
        assert!(gate.holds_raw(5));
    }

    #[test]
    fn late_answer_for_the_previous_field_is_ignored() {
        let mut gate = PasswordGate::default();
        let old = gate.invalidate(0);
        let new = gate.invalidate(10);
        assert!(!gate.resolve(old, 7, Answer::NotPassword));
        assert!(gate.holds_raw(20), "still waiting for the new field");
        assert!(gate.resolve(new, 7, Answer::Password));
        assert!(gate.holds_raw(20));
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
        assert!(!gate.holds_raw(0));
    }
}
