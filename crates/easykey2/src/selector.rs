//! Path selector.
//!
//! R-ARCH-2: exactly one path owns a composition. The decision is
//! taken at focus or composition start and never flips
//! mid-composition. The selector reads the TIP activation
//! handshake over IPC and latches the decision per composition.
//!
//! The versioned wire schema is in `easykey-tip` (`docs/ipc-schema.json`,
//! `IPC_SCHEMA_VERSION` 1.0.0 in `easykey-tip/src/ipc.rs`). The settings
//! snapshot in the handshake is built against the loopback stub
//! ([`LoopbackIpcStub`]): the same semantic messages the shell needs
//! (settings snapshot at activation, change events after writes).
//! The TIP activation report half is live: the shell builds it from
//! the `tip_activation` wire message via [`LiveTipActivation`], whose
//! major-version gate refuses a peer on another schema major (unknown,
//! never "active"). The stub-era [`NoTipReport`] stays for hosts with
//! no TIP report. Switching sources never changes the latch logic.
//!
//! Clean-room: written from `docs/architecture.md` sections 2, 5 and
//! 6, `docs/requirements.md` R-ARCH-2/R-ARCH-4 and the in-repo IPC
//! stub. 1.x source was not opened.

use crate::ipc::{IpcClient, IpcError};

/// Which path owns the current (or next) composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivePath {
    /// The TSF text service owns input; the hook passes keys through.
    Tip,
    /// No TIP is active; the low-level hook composes via the engine.
    Hook,
    /// Neither path composes: a Legacy instance runs (R-ARCH-4) or
    /// the desktop is secure (architecture.md section 4).
    PassThrough,
}

/// Why the selector chose a path. Shown in the tray status line and
/// the Settings "Typing in now" row (architecture.md section 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathDecision {
    pub path: ActivePath,
    pub reason: &'static str,
}

/// Raw inputs sampled at focus or composition start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectorInputs {
    /// TIP activation report for the focused context: `Some(true)`
    /// when the TIP confirmed activation over IPC, `Some(false)`
    /// when it reported inactive, `None` when unknown (no
    /// server yet, or the focused host cannot report).
    pub tip_active: Option<bool>,
    /// Legacy guard verdict (R-ARCH-4).
    pub legacy_running: bool,
    /// Secure desktop: unreachable for both paths.
    pub secure_desktop: bool,
}

impl SelectorInputs {
    /// The hook may compose only when the TIP is confirmed inactive
    /// or its state is unknown *and* nothing forbids composition.
    /// A confirmed-active TIP always wins: both-paths-active is a
    /// defect, never a tie to break toward the hook.
    pub fn decide(&self) -> PathDecision {
        if self.legacy_running {
            return PathDecision {
                path: ActivePath::PassThrough,
                reason: "EasyKey Legacy is running",
            };
        }
        if self.secure_desktop {
            return PathDecision {
                path: ActivePath::PassThrough,
                reason: "secure desktop is unreachable",
            };
        }
        match self.tip_active {
            Some(true) => PathDecision {
                path: ActivePath::Tip,
                reason: "TIP reported activation over IPC",
            },
            Some(false) => PathDecision {
                path: ActivePath::Hook,
                reason: "TIP reported inactive",
            },
            None => PathDecision {
                path: ActivePath::Hook,
                reason: "no TIP activation report; hook owns the composition",
            },
        }
    }
}

/// TIP activation report source. The loopback settings stub cannot
/// report activation; the live server does via
/// [`LiveTipActivation`]. All sources implement this trait so the
/// handshake below does not change.
pub trait TipActivationSource {
    fn tip_active(&self) -> Option<bool>;
}

/// Absence of a TIP activation report: hosts with no TIP report.
/// Unknown, never "active", so the selector can never wrongly idle
/// the hook while a TIP silently ignores the host.
pub struct NoTipReport;

impl TipActivationSource for NoTipReport {
    fn tip_active(&self) -> Option<bool> {
        None
    }
}

/// Live IPC schema version (`docs/ipc-schema.json`): the contract
/// [`LiveTipActivation`] reports are decoded against.
pub const LIVE_IPC_SCHEMA_VERSION: &str = "1.0.0";

/// Major-version gate for the live schema: a peer on another major
/// is refused (treated as unknown), never guessed.
pub fn live_schema_compatible(peer: &str) -> bool {
    peer.split('.').next() == LIVE_IPC_SCHEMA_VERSION.split('.').next()
}

/// TIP activation report decoded from the live `tip_activation`
/// wire message (`active`, `pid`, `profile_langid`,
/// `schema_version`). The shell constructs this from the message the
/// TIP pushed over the per-user named pipe; only the `active` bit and
/// the schema gate feed the selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveTipActivation {
    pub active: bool,
    pub schema_version: String,
}

impl LiveTipActivation {
    pub fn new(active: bool, schema_version: impl Into<String>) -> Self {
        LiveTipActivation {
            active,
            schema_version: schema_version.into(),
        }
    }
}

impl TipActivationSource for LiveTipActivation {
    fn tip_active(&self) -> Option<bool> {
        if live_schema_compatible(&self.schema_version) {
            Some(self.active)
        } else {
            None
        }
    }
}

/// The IPC activation handshake: one settings snapshot revision plus
/// the TIP activation report for the focused context. Built at focus
/// or composition start; the selector latches the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivationHandshake {
    pub settings_revision: u64,
    pub tip_active: Option<bool>,
    pub snapshot_ok: bool,
}

impl ActivationHandshake {
    pub fn via<C: IpcClient, T: TipActivationSource>(
        client: &C,
        tip: &T,
    ) -> Result<Self, IpcError> {
        let snapshot = client.snapshot()?;
        Ok(ActivationHandshake {
            settings_revision: snapshot.revision,
            tip_active: tip.tip_active(),
            snapshot_ok: true,
        })
    }

    pub fn inputs(&self, legacy_running: bool, secure_desktop: bool) -> SelectorInputs {
        SelectorInputs {
            tip_active: self.tip_active,
            legacy_running,
            secure_desktop,
        }
    }
}

/// Per-composition path latch (R-ARCH-2).
///
/// `begin` samples the inputs and latches the decision; `current`
/// returns the latched path for every keystroke until `commit`
/// releases it. Mid-composition input changes (a late TIP report, a
/// focus flutter) never flip the owner.
#[derive(Clone, Debug)]
pub struct LatchedPath {
    latched: Option<PathDecision>,
}

impl LatchedPath {
    pub fn new() -> Self {
        LatchedPath { latched: None }
    }

    /// Latch the decision for a new composition. Calling `begin`
    /// while latched replaces the latch: the caller (hook driver)
    /// only calls it when no composition is open.
    pub fn begin(&mut self, inputs: SelectorInputs) -> PathDecision {
        let decision = inputs.decide();
        self.latched = Some(decision.clone());
        decision
    }

    /// The latched owner, or the fresh decision when idle. When idle
    /// (no composition open) there is nothing to protect from
    /// flipping, so the current inputs decide directly.
    pub fn current(&self, inputs: SelectorInputs) -> PathDecision {
        match &self.latched {
            Some(decision) => decision.clone(),
            None => inputs.decide(),
        }
    }

    /// Release the latch at commit (or Esc). The next keystroke
    /// starts a new composition with fresh inputs.
    pub fn commit(&mut self) {
        self.latched = None;
    }

    pub fn is_latched(&self) -> bool {
        self.latched.is_some()
    }

    /// Whether the hook processes keystrokes right now: latched to
    /// Hook, or (when idle) the fresh inputs select Hook.
    pub fn hook_enabled(&self, inputs: SelectorInputs) -> bool {
        self.current(inputs).path == ActivePath::Hook
    }
}

impl Default for LatchedPath {
    fn default() -> Self {
        LatchedPath::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::LoopbackIpcStub;
    use crate::settings::Settings;

    fn inputs(tip_active: Option<bool>, legacy_running: bool) -> SelectorInputs {
        SelectorInputs {
            tip_active,
            legacy_running,
            secure_desktop: false,
        }
    }

    #[test]
    fn tip_active_selects_tip_with_reason() {
        let decision = inputs(Some(true), false).decide();
        assert_eq!(decision.path, ActivePath::Tip);
        assert!(!decision.reason.is_empty());
    }

    #[test]
    fn no_tip_report_selects_hook() {
        // No report (host without TIP): unknown means the hook
        // composes, per architecture.md section 2.
        let decision = inputs(None, false).decide();
        assert_eq!(decision.path, ActivePath::Hook);
    }

    #[test]
    fn legacy_running_forces_pass_through_over_tip() {
        let decision = inputs(Some(true), true).decide();
        assert_eq!(decision.path, ActivePath::PassThrough);
        assert!(decision.reason.contains("Legacy"));
    }

    #[test]
    fn secure_desktop_forces_pass_through() {
        let decision = SelectorInputs {
            tip_active: None,
            legacy_running: false,
            secure_desktop: true,
        }
        .decide();
        assert_eq!(decision.path, ActivePath::PassThrough);
    }

    #[test]
    fn latch_never_flips_mid_composition() {
        // A TIP report arriving mid-composition must not steal
        // the composition from the hook, and losing the report must
        // not hand a TIP-owned composition to the hook.
        let mut latch = LatchedPath::new();
        let first = latch.begin(inputs(None, false));
        assert_eq!(first.path, ActivePath::Hook);
        // TIP activates mid-composition: the hook keeps ownership.
        let mid = latch.current(inputs(Some(true), false));
        assert_eq!(mid.path, ActivePath::Hook);
        assert!(latch.hook_enabled(inputs(Some(true), false)));
        latch.commit();
        // After commit the fresh inputs decide: TIP owns the next one.
        let next = latch.current(inputs(Some(true), false));
        assert_eq!(next.path, ActivePath::Tip);
        assert!(!latch.hook_enabled(inputs(Some(true), false)));
    }

    #[test]
    fn latch_holds_tip_across_report_loss() {
        let mut latch = LatchedPath::new();
        latch.begin(inputs(Some(true), false));
        // Report lost mid-composition: TIP keeps ownership.
        assert_eq!(latch.current(inputs(None, false)).path, ActivePath::Tip);
        assert!(!latch.hook_enabled(inputs(None, false)));
        latch.commit();
        assert_eq!(latch.current(inputs(None, false)).path, ActivePath::Hook);
    }

    #[test]
    fn selector_never_both_active() {
        // exactly one path owns input across the
        // whole input matrix, including every mid-composition flip.
        // `hook_drives` and `tip_drives` are never true together.
        let states = [Some(true), Some(false), None];
        for &at_begin in &states {
            for &legacy in &[false, true] {
                for &secure in &[false, true] {
                    for &at_key in &states {
                        let mut latch = LatchedPath::new();
                        let begin_inputs = SelectorInputs {
                            tip_active: at_begin,
                            legacy_running: legacy,
                            secure_desktop: secure,
                        };
                        let decision = latch.begin(begin_inputs);
                        let key_inputs = SelectorInputs {
                            tip_active: at_key,
                            legacy_running: legacy,
                            secure_desktop: secure,
                        };
                        let current = latch.current(key_inputs);
                        // The latch holds the begin decision.
                        assert_eq!(current, decision);
                        let hook_drives = current.path == ActivePath::Hook;
                        let tip_drives = current.path == ActivePath::Tip;
                        assert!(
                            !(hook_drives && tip_drives),
                            "both paths active: begin={at_begin:?} key={at_key:?} legacy={legacy} secure={secure}"
                        );
                        // Exactly one owner, or explicit pass-through.
                        assert!(
                            hook_drives || tip_drives || current.path == ActivePath::PassThrough,
                            "no owner: begin={at_begin:?} key={at_key:?}"
                        );
                        latch.commit();
                    }
                }
            }
        }
    }

    #[test]
    fn both_paths_active_negative_hook_stays_idle() {
        // Negative case: the TIP is confirmed active and something
        // still asks for the hook. The hook must stay idle — losing
        // or double composition is worse than no composition.
        let mut latch = LatchedPath::new();
        latch.begin(inputs(Some(true), false));
        // Even if the keystroke-time inputs claim the hook should
        // run, the latch holds TIP ownership.
        assert!(!latch.hook_enabled(inputs(Some(false), false)));
        assert!(!latch.hook_enabled(inputs(None, false)));
        latch.commit();
    }

    #[test]
    fn handshake_against_stub_carries_revision_and_unknown_tip() {
        let client = LoopbackIpcStub::new(Settings::default());
        let handshake = ActivationHandshake::via(&client, &NoTipReport).unwrap();
        assert_eq!(handshake.settings_revision, 0);
        assert_eq!(handshake.tip_active, None);
        assert!(handshake.snapshot_ok);
        let decision = handshake.inputs(false, false).decide();
        assert_eq!(decision.path, ActivePath::Hook);
    }

    #[test]
    fn live_tip_report_selects_tip_over_hook() {
        // Live schema 1.0.0: a confirmed-active TIP idles the hook.
        let live = LiveTipActivation::new(true, LIVE_IPC_SCHEMA_VERSION);
        assert_eq!(live.tip_active(), Some(true));
        let client = LoopbackIpcStub::new(Settings::default());
        let handshake = ActivationHandshake::via(&client, &live).unwrap();
        assert_eq!(handshake.tip_active, Some(true));
        let decision = handshake.inputs(false, false).decide();
        assert_eq!(decision.path, ActivePath::Tip);
    }

    #[test]
    fn live_tip_incompatible_major_is_unknown_hook_composes() {
        // Another schema major is refused: unknown, so the hook owns
        // the composition rather than guessing.
        assert!(!live_schema_compatible("2.0.0"));
        assert!(live_schema_compatible("1.9.9"));
        let live = LiveTipActivation::new(true, "2.0.0");
        assert_eq!(live.tip_active(), None);
        let decision = handshake_inputs_for(&live).decide();
        assert_eq!(decision.path, ActivePath::Hook);
    }

    fn handshake_inputs_for(tip: &LiveTipActivation) -> SelectorInputs {
        let client = LoopbackIpcStub::new(Settings::default());
        ActivationHandshake::via(&client, tip)
            .unwrap()
            .inputs(false, false)
    }

    #[test]
    fn legacy_running_hook_inactive_and_notice_state() {
        use crate::legacy_guard;
        let detection = legacy_guard::legacy_running(
            &[r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"],
            false,
        );
        assert!(detection.running);
        assert_eq!(
            detection.notice(),
            Some(legacy_guard::LEGACY_RUNNING_NOTICE)
        );
        let inputs = SelectorInputs {
            tip_active: Some(true),
            legacy_running: detection.running,
            secure_desktop: false,
        };
        let mut latch = LatchedPath::new();
        let decision = latch.begin(inputs);
        assert_eq!(decision.path, ActivePath::PassThrough);
        assert!(!latch.hook_enabled(inputs));
    }

    #[test]
    fn tip_active_hook_idle() {
        let inputs = SelectorInputs {
            tip_active: Some(true),
            legacy_running: false,
            secure_desktop: false,
        };
        let mut latch = LatchedPath::new();
        latch.begin(inputs);
        assert!(!latch.hook_enabled(inputs));
    }
}
