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

/// Longest time a missing answer may hold typing raw.
pub const PENDING_CAP_MS: u64 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Password,
    NotPassword,
    /// The app gave no usable answer (no UI Automation, timed out).
    Unavailable,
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

    /// Store a probe result for `window`. Stale generations are ignored.
    pub fn resolve(&mut self, generation: u32, window: usize, answer: Answer) -> bool {
        if generation != self.generation {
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
