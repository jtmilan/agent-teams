//! Agent Teams — cross-harness state adapter core (Plan 01-01).
//!
//! Encodes the `core/hooks/SIGNALS.md` contract: a tagged raw hook event →
//! a normalized [`AgentState`] `{state, waiting_reason, needs_human}` (D4), plus
//! the queue [`rank`]ing ("who needs me").
//!
//! Core principle (D9): a `beforeShellExecution` / `PreToolUse` interception is
//! NOT a block on its own — it fires before every command. Whether it is a
//! "needs-you" wait is a function of the **policy decision** the injected writer
//! returned (`Allow` ⇒ routine; `Defer` ⇒ handed to the human via the native
//! prompt). The writer tags the event with that [`Decision`]; this core reads it.
//!
//! The core has no clock and does no I/O — event time is passed in — so it is
//! fully unit-testable offline (no external dependencies).

/// Per-workspace hook injection (Task 3).
pub mod inject;

/// events.jsonl reader + workspace discovery for the CLI (Task 4).
pub mod watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harness {
    Claude,
    Cursor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Working,
    Waiting,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitingReason {
    Approval,
    Question,
    TurnEnd,
    RateLimit,
}

/// The policy decision the injected writer made at an interception event (D9).
/// `Allow` = auto-allowed (allowlisted/safe) → routine. `Defer` = handed to the
/// human → the harness shows its native prompt (Model A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Defer,
}

/// A raw hook event after the writer tagged it. `event` is the harness's own
/// event name, verbatim from SIGNALS.md. `decision` is present only for
/// interception events (`beforeShellExecution` / `preToolUse` / `PreToolUse`);
/// the writer always tags those.
#[derive(Debug, Clone)]
pub struct RawEvent {
    pub harness: Harness,
    pub event: String,
    pub decision: Option<Decision>,
    /// event time in unix millis (passed in by the caller — keeps the core testable)
    pub at: u64,
}

/// Normalized state of one workspace's agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentState {
    pub state: State,
    pub waiting_reason: Option<WaitingReason>,
    pub needs_human: bool,
    /// when this state began (unix millis) — drives the wait-time tie-break
    pub since: u64,
}

impl AgentState {
    fn make(state: State, reason: Option<WaitingReason>, since: u64) -> Self {
        AgentState {
            state,
            waiting_reason: reason,
            needs_human: needs_human(reason),
            since,
        }
    }
}

/// `needs_human` is true ONLY for a genuine human-blocking wait (approval or
/// question). `rate_limit` routes to the scheduler, not you; done / working /
/// error never block on you. (D4 / D9)
pub fn needs_human(reason: Option<WaitingReason>) -> bool {
    matches!(
        reason,
        Some(WaitingReason::Approval) | Some(WaitingReason::Question)
    )
}

/// Map a tagged raw event → normalized [`AgentState`], per SIGNALS.md.
pub fn normalize(ev: &RawEvent) -> AgentState {
    use Harness::*;
    use State::*;
    use WaitingReason::*;

    let (state, reason) = match (ev.harness, ev.event.as_str()) {
        // ---- claude (events confirmed against installed ~/.claude/settings.json + Vibeyard) ----
        (Claude, "SessionStart") => (Working, None),
        (Claude, "UserPromptSubmit") => (Working, None),
        // PreToolUse is an interception; only a `Defer` (permissionDecision: ask) is a block.
        (Claude, "PreToolUse") => match ev.decision {
            Some(Decision::Defer) => (Waiting, Some(Approval)),
            _ => (Working, None),
        },
        (Claude, "PostToolUse") => (Working, None),
        // THE BLOCK — Vibeyard maps PermissionRequest → `input` (needs you).
        (Claude, "PermissionRequest") => (Waiting, Some(Approval)),
        (Claude, "PermissionDenied") => (Working, None),
        // Soft needs-input signal; secondary to PermissionRequest.
        (Claude, "Notification") => (Waiting, Some(Question)),
        // Stop = turn-done, NOT blocked (D4).
        (Claude, "Stop") => (Done, Some(TurnEnd)),
        (Claude, "StopFailure") => (Error, None),
        (Claude, "SubagentStop") => (Working, None),

        // ---- cursor (spike-observed events + by-design flag semantics) ----
        (Cursor, "sessionStart") => (Working, None),
        // Interception: Defer ⇒ native prompt = the block; Allow ⇒ routine (no false positive).
        // None defaults to routine (the writer always tags; this guards against flicker).
        (Cursor, "beforeShellExecution") | (Cursor, "preToolUse") => match ev.decision {
            Some(Decision::Defer) => (Waiting, Some(Approval)),
            _ => (Working, None),
        },
        (Cursor, "afterShellExecution") => (Working, None),
        (Cursor, "stop") => (Done, Some(TurnEnd)),
        // Not a hook — surfaced via stderr by a Phase-02 supervisor; needs_human=false.
        (Cursor, "resource_exhausted") => (Waiting, Some(RateLimit)),

        // ---- unknown event: assume the agent is working, never a false block ----
        _ => (Working, None),
    };

    AgentState::make(state, reason, ev.at)
}

/// Priority for the ranked queue: approval > question > turn_end > rate_limit > none.
fn reason_priority(reason: Option<WaitingReason>) -> u8 {
    match reason {
        Some(WaitingReason::Approval) => 0,
        Some(WaitingReason::Question) => 1,
        Some(WaitingReason::TurnEnd) => 2,
        Some(WaitingReason::RateLimit) => 3,
        None => 4,
    }
}

/// Rank workspaces for "who needs me" (AC-4): `needs_human` first, then
/// approval > question > turn_end, tie-broken by longest wait (earliest `since`).
/// Stable; returns a new ordered Vec.
pub fn rank<T: Clone>(items: &[(T, AgentState)]) -> Vec<(T, AgentState)> {
    let mut v: Vec<(T, AgentState)> = items.to_vec();
    v.sort_by(|a, b| {
        let (sa, sb) = (a.1, b.1);
        sb.needs_human
            .cmp(&sa.needs_human) // true first
            .then(reason_priority(sa.waiting_reason).cmp(&reason_priority(sb.waiting_reason)))
            .then(sa.since.cmp(&sb.since)) // earliest start = longest wait first
    });
    v
}
