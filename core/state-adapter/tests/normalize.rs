//! AC-1 (per-state normalization) + AC-4 (ranking) coverage, incl. the
//! no-false-positive case and the two explicit non-cases. Dependency-free.

use state_adapter::*;

fn ev(h: Harness, e: &str, d: Option<Decision>) -> RawEvent {
    RawEvent {
        harness: h,
        event: e.to_string(),
        decision: d,
        at: 0,
    }
}

#[test]
fn cursor_defer_is_a_block_allow_is_not() {
    // defer ⇒ genuine block
    let s = normalize(&ev(Harness::Cursor, "beforeShellExecution", Some(Decision::Defer)));
    assert_eq!(s.state, State::Waiting);
    assert_eq!(s.waiting_reason, Some(WaitingReason::Approval));
    assert!(s.needs_human);

    // allow ⇒ routine, NOT a block (no false-positive flicker — D9)
    let s = normalize(&ev(Harness::Cursor, "beforeShellExecution", Some(Decision::Allow)));
    assert_eq!(s.state, State::Working);
    assert!(!s.needs_human);

    // preToolUse behaves the same as beforeShellExecution
    let s = normalize(&ev(Harness::Cursor, "preToolUse", Some(Decision::Defer)));
    assert!(s.needs_human);
}

#[test]
fn cursor_lifecycle() {
    assert_eq!(
        normalize(&ev(Harness::Cursor, "sessionStart", None)).state,
        State::Working
    );
    assert_eq!(
        normalize(&ev(Harness::Cursor, "afterShellExecution", None)).state,
        State::Working
    );
    let stop = normalize(&ev(Harness::Cursor, "stop", None));
    assert_eq!(stop.state, State::Done);
    assert_eq!(stop.waiting_reason, Some(WaitingReason::TurnEnd));
    assert!(!stop.needs_human, "clean stop is done, not a block");
}

#[test]
fn rate_limit_is_not_needs_human() {
    let s = normalize(&ev(Harness::Cursor, "resource_exhausted", None));
    assert_eq!(s.state, State::Waiting);
    assert_eq!(s.waiting_reason, Some(WaitingReason::RateLimit));
    assert!(!s.needs_human, "rate limit routes to the scheduler, not you");
}

#[test]
fn claude_permission_request_is_the_block() {
    let s = normalize(&ev(Harness::Claude, "PermissionRequest", None));
    assert_eq!(s.state, State::Waiting);
    assert_eq!(s.waiting_reason, Some(WaitingReason::Approval));
    assert!(s.needs_human, "PermissionRequest = claude awaiting your approval");
}

#[test]
fn claude_stop_is_never_a_block() {
    let s = normalize(&ev(Harness::Claude, "Stop", None));
    assert_eq!(s.state, State::Done);
    assert_eq!(s.waiting_reason, Some(WaitingReason::TurnEnd));
    assert!(!s.needs_human, "Stop = turn-done, never a block (D4)");
}

#[test]
fn claude_routine_events_are_working() {
    for e in ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse"] {
        let s = normalize(&ev(Harness::Claude, e, None));
        assert_eq!(s.state, State::Working, "{e} should be working, not a block");
        assert!(!s.needs_human);
    }
}

#[test]
fn ranking_needs_human_then_reason_then_wait() {
    let approval_new = AgentState {
        state: State::Waiting,
        waiting_reason: Some(WaitingReason::Approval),
        needs_human: true,
        since: 100,
    };
    let approval_old = AgentState { since: 50, ..approval_new };
    let question = AgentState {
        state: State::Waiting,
        waiting_reason: Some(WaitingReason::Question),
        needs_human: true,
        since: 10, // small wait, but still below approvals (reason breaks the tie first)
    };
    let turn_end = AgentState {
        state: State::Done,
        waiting_reason: Some(WaitingReason::TurnEnd),
        needs_human: false,
        since: 1,
    };
    let working = AgentState {
        state: State::Working,
        waiting_reason: None,
        needs_human: false,
        since: 1,
    };

    let items = vec![
        ("working", working),
        ("turn_end", turn_end),
        ("question", question),
        ("approval_new", approval_new),
        ("approval_old", approval_old),
    ];
    let order: Vec<&str> = rank(&items).into_iter().map(|(k, _)| k).collect();
    assert_eq!(
        order,
        vec!["approval_old", "approval_new", "question", "turn_end", "working"]
    );
}

// Pin each behaviorally-meaningful claude event→state arm directly (the in-crate
// matrix test only asserts the needs_human==needs_human(reason) tautology, which
// holds for ANY mapping — so a remap of these arms would silently corrupt the queue).

#[test]
fn claude_notification_is_a_question_block() {
    // the SOLE producer of WaitingReason::Question — a needs_human signal.
    let s = normalize(&ev(Harness::Claude, "Notification", None));
    assert_eq!(s.state, State::Waiting);
    assert_eq!(s.waiting_reason, Some(WaitingReason::Question));
    assert!(s.needs_human, "Notification = claude soft needs-input signal");
}

#[test]
fn claude_stop_failure_is_error_not_done() {
    // the SOLE producer of State::Error — distinct from a clean Stop→Done.
    let s = normalize(&ev(Harness::Claude, "StopFailure", None));
    assert_eq!(s.state, State::Error);
    assert_eq!(s.waiting_reason, None);
    assert!(!s.needs_human, "an error is not a human block");
}

#[test]
fn claude_subagent_stop_stays_working_not_turn_end() {
    // a distinct arm — must NOT be mis-mapped to Done/TurnEnd like the sibling "Stop".
    let s = normalize(&ev(Harness::Claude, "SubagentStop", None));
    assert_eq!(s.state, State::Working);
    assert_eq!(s.waiting_reason, None);
    assert!(!s.needs_human);
}

#[test]
fn claude_permission_denied_resumes_working_not_a_block() {
    // 'denied' explicitly does NOT block (distinct from PermissionRequest→Approval).
    let s = normalize(&ev(Harness::Claude, "PermissionDenied", None));
    assert_eq!(s.state, State::Working);
    assert!(!s.needs_human, "a denied permission resumes work, it does not block");
}
