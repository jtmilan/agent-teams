---
phase: 05-hud-scheduler-voice
plan: 03
type: execute
status: complete
loop: PLAN ✓ APPLY ✓ UNIFY ✓
---

# 05-03 SUMMARY — BridgeVoice (speak top-of-queue reply + inject to PTY)

**Delivered:** PR #24 (`feat/05-03-voice`, commit `8ab0f00`) → merged to main `7c47aac`. **Finishes milestone v1.**
**APPLY method:** second 6-pane **Bridge** run (`bridge/2026-06-03-175140`) → file-disjoint lanes → **delta peeled off the stacked worktrees** (diff-vs-main) + re-verified on main. Fan-in report's claims were NOT trusted — independently verified, and several were corrected (below).

## What was built

### Backend — `app/src-tauri/src/lib.rs` (lane p0)
- **`speak(text: String)`** Tauri command — **non-blocking**: shells `/usr/bin/say` via a **detached spawn** (no `.wait()`/`.output()`, `Stdio::null`), best-effort, returns `()` (can never error the caller). Registered in `invoke_handler![]`.
- Pure helpers (4 inline `voice_tests`): `say_args(&str) -> Vec<String>` = `["--", text]` (flag/injection-proof — text passes after end-of-options, so a leading `-` or shell metachars are inert argv, never a shell string); `should_speak(&str) -> bool` (blank = no-op); `spawn_detached(program, args)`.
- **No new injection path** — injection reuses the existing `send_input(id, data)`.

### Frontend — `app/src/{main.js,index.html,styles.css}` (lane p1)
- **"Speak & Send"** voice reply (topbar button + **⌘⇧R**) bound to the **top-of-queue `needs_human`** agent (same target as ⌘⇧J, minus dead panes), locked on open so a queue reshuffle can't redirect it. Compose `<textarea>` (nothing pre-filled).
- Send: collapse to one line (`replace(/\s*\n\s*/g," ").trim()`) → `invoke('speak', {text})` **best-effort** (voice never blocks the reply) → `invoke('send_input', {id, data: reply + "\n"})` (one line, single trailing newline — TUI submit). Toast `Sent to {id}`.
- **Empty-queue / dead-pane safety:** no target → toast, modal won't open; on `Err("workspace is no longer alive")` → `markPaneDead`, toast "1 pane dead, skipped", **red error dot** — finishing the **D30 UI half** (a `dead` tier ranked ABOVE `needs` so a lingering `needs_human` can't mask red).
- **Model-A (D9-D10):** human authors + explicitly sends every reply; no LLM generation, no auto-send.
- Preserves PR #20's `admitPending` reload-desync recovery (the Bridge worktree built on the pre-fix `main.js`; re-applied at assembly so the regression guard stays green).

## Acceptance criteria

| AC | Result |
|----|--------|
| AC-1 speak the reply aloud (non-blocking) | ✅ detached `say`; **GUI-verified audible** |
| AC-2 inject into the top-of-queue blocked pane only | ✅ `send_input(topId, …)`, never broadcast |
| AC-3 one line, single trailing newline | ✅ newline-collapse + `+ "\n"` |
| AC-4 dead-pane / empty-queue safety | ✅ guarded; toast; red dot |
| AC-5 human authors every reply (no auto-answer) | ✅ Model-A preserved |
| AC-6 STT engine decided with evidence | ✅ D35: whisper.cpp `ggml-tiny.en` (spike); live capture → 05-04 |

## Verification
- `cargo test -p app`: **19 unit (incl. 4 `voice_tests`) + 6 smoke green**; the `admitPending` regression guard intact. `node --check` OK. supervisor 9 / state-adapter 8 — no regression.
- **GUI gate (user-verified):** "it works — I can hear the narration / type the things I sent." ✅ merged.

## Report corrections (vs `bridge/2026-06-03-175140/final.md`) — the integration re-verify the report itself demanded
1. **§3 "05-02 `runs.jsonl` debt OPEN / `cargo test -p app` fails" — FALSE.** A stale-tree artifact (p5 ran at base `44e0603`, pre-scheduler). main has `runs.jsonl` + passing AC-5; `cargo test -p app` green.
2. **p1 wholesale-copy would have reverted PR #20's `admitPending` fix** (the worktree built on the pre-fix `main.js`). Caught + restored; the `p4_scheduler_admit_event…` guard confirms green.
3. **p5's `phase05_03_smoke.rs` was speculative** — asserted an API neither writer shipped (`say_args->Option`, `Command::new` inside `speak`, JS `topId`/`line+"\n"`, doc strings `0.60`/`74 MB`) and coupled to an unwritten SUMMARY. **Dropped** for the PR; rewrite against real symbols is a follow-up. p0's `voice_tests` + the GUI gate carry verification.
4. **p4 was a stale integration tree** (scheduler-only) — discarded.

**Root cause of the noise:** the `ws25346x0-p*` worktrees were reused at stale bases across both Bridge runs (never reset), so each lane stacked. Next run must start from clean worktrees.

## Decisions
- **D35** implemented (BridgeVoice speak+inject; whisper.cpp `ggml-tiny.en` for the deferred STT input half).
- **D36/D37/D38** recorded as plans this session (05-04 mic, 06-01 SSOT rewire, 06-02 Phase B) — see those plan docs; not code.

## Deferred / follow-ups
- 05-04: live mic→whisper→reply-field (D36).
- Rewrite QE voice smoke against the shipped symbols.
- Optional `speak` zombie reaper (deliberately omitted to honor "never `.wait()`").

## Files
`app/src-tauri/src/lib.rs` · `app/src/main.js` · `app/src/index.html` · `app/src/styles.css`

**Loop:** PLAN ✓ APPLY ✓ UNIFY ✓ — **Phase 05 COMPLETE (3/3). Milestone v1 DONE.** Next: v0.2 release (`.paul/RELEASE-v0.2-PLAN.md`).
