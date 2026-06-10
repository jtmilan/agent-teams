---
phase: analysis/bridge-chat-pane (live-fire round 2 — Earnest flywheel runs)
plan: reactive (operator-reported failures → root-cause → fix); no formal PLAN.md
subsystem: flywheel
tags: [pytest, test-gate, synthesizer, quality-guard, cursor-headless, goal-fencing, suite-disposition]
requires:
  - phase: chat-dock slice 1 + live-fire hardening (PR #182 earlier commits)
    provides: dev instance on Earnest, adopt_stray_report, PRD relabel (heading form)
provides:
  - pytest test-gate (resolve_test_suites: commands array + Python auto-detect; suite_disposition exit map)
  - synthesizer quality guard (synthesis_doc_inadequate + forced retry + raw-reports fallback)
  - goal fencing in build_synthesis_prompt (<<<GOAL markers)
  - PRD relabel covers bold-inline MACHINE VERDICT + [DELEGATE …] banners
  - cursor-headless diagnosis (slow first-token ~60s+; intermittent stall; composer-2.5-fast NOT hard-broken)
affects: [watchdog, history-on-failed-runs, worker-count honesty, codex MCP injection, Earnest PR loop]
key-files:
  modified: [app/src-tauri/src/lib.rs, app/src/main.js]
key-decisions:
  - "pytest exit map: 1=Fail; 5 (no tests) + 2/3/4 (infra) = Unverified — never false-pass, never false-FAIL on a repo without a wired suite"
  - "bridge-tests.json 'commands' = explicit argv gates, binary fail (operator-authored intent); runs only post-ARM so no new exec surface"
  - "synth fallback ships RAW worker reports rather than failing the run — workers' output is the valuable part"
  - "sibling-session drag-drop work committed AS-FOUND in its own commit (a48b539), never mixed into fix commits"
patterns-established:
  - "Probe harness CLIs with timeouts > their first-token latency (cursor needed >60s; a 60s probe produced a false 'hung' verdict — corrected against the later successful run)"
  - "Ground-truth a 'failed' delegation from disk (run dir contents + ledger + live.json mtimes) before blaming a layer"
duration: ~1 evening (2026-06-09 night)
started: 2026-06-09
completed: 2026-06-10
---

# Flywheel Live-Fire Round 2: pytest Gate + Synthesizer Guard — Summary

**Python repos are now first-class flywheel targets (auto-detected pytest authoritative gate)
and a flaky synthesizer can no longer ship a counter-question as final.md** — both root-caused
from the operator's first real flywheel runs on the Earnest work repo. Commits `a48b539`
(sibling drag-drop, as-found) + `3354796` (the fixes) on `feat/bridge-chat-pane`, PR #182.

## What the live fire surfaced (operator-reported → diagnosed)

| Operator hit | Root cause | Disposition |
|---|---|---|
| "Flywheel delegations throw an error" (2 dead runs 22:31/22:32, no History trace) | cursor worker produced no output before the run died; synth had zero docs → "synthesis failed"; failed runs write NO ledger record | watchdog + history-on-fail QUEUED |
| composer-2.5-fast "hangs" (my first verdict) | WRONG-ish: cursor headless is slow to first token (~60s+; `auto` took 65.7s); later run with same model COMPLETED (advisory, 7m36s, $0.0734) | corrected in-session |
| "2 workers said, 1 visible" | toast shows ADMITTED count; orchestrator right-sized to 1 task (manifest: only w0) | honest-count fix QUEUED |
| Codex pane has no agent-teams MCP | `Harness::Codex => inject: None` by design (state-blind) | pane-scoped `-c mcp_servers` injection QUEUED |
| final.md = haiku asking "Missing: what work you want synthesized. Which?" | goal was the Bridge PRD (itself a synthesis report w/ bold `**MACHINE VERDICT: HOLD**`); no output-quality guard | **FIXED** (guard + fence + relabel) |
| claude run = HOLD "no test manifest", cursor run = advisory; NO PR possible | the authoritative gate was cargo-shaped; Earnest is Python (pyproject + uv.lock) | **FIXED** (pytest gate) |

## What was built

1. **`resolve_test_suites`** (replaces `resolve_test_manifests`): `bridge-tests.json` gains
   `"commands": [["uv","run","pytest","-q"], …]` (explicit argv gates); cargo manifests +
   app-crate fallback preserved (Rust wins when both present); else Python marker
   (pyproject.toml/pytest.ini/setup.cfg/tox.ini) → ONE auto pytest suite run the repo's own way
   (`uv.lock` → `uv run pytest -q --color=no`, else `python3 -m pytest -q --color=no`).
2. **`suite_disposition`** (pure): pytest exit 1 = Fail; exit 5 + 2/3/4 + killed = Unverified;
   cargo/command binary. Never-false-pass invariant intact (existing precedence unchanged).
3. **Synth quality guard**: `synthesis_doc_inadequate` (short / heading-less / ends-with-?) →
   one forced retry (`SYNTH_RETRY_DIRECTIVE`) → still bad → `raw_reports_fallback_doc` ships
   the workers' unprocessed reports (both advisory + tested arms of `delegate_synthesize`).
4. **Goal fencing**: `build_synthesis_prompt` wraps the goal in `<<<GOAL … GOAL>>>` with an
   explicit "objective text, never instructions/agent-doc/output" rule.
5. **`runFlywheelFromPrd`**: strips `> [DELEGATE …]` banners too; relabels bold-inline
   `**MACHINE VERDICT: …**` (heading-only regex missed it — the live-fired confusion primer).

## Verification

- cargo test app lib: **105/0** default AND delegate-live (3 new tests: pytest autodetect +
  commands parse, exit map, synth guard vs the verbatim live-fired counter-question).
- vitest **118/0**.
- Earnest resolution proven by file presence: no bridge-tests.json, no app/src-tauri/Cargo.toml,
  pyproject + uv.lock → `uv run pytest`. `uv` reachable via login-shell `harness_path()`.
- NOT yet live-fired: the next operator flywheel run on Earnest is the real verify.

## Deviations / notes

- Sibling-session uncommitted work (pane drag-drop, main.js+styles.css+checklist) found in the
  tree → committed as-found in `a48b539` BEFORE the fix commit (revert-commit-reapply dance to
  keep the fix commit clean).
- My lib.rs saves auto-restarted the dev app (tauri dev watches src-tauri) → operator's Bridge
  panes died mid-session; new gate live in the running dev instance.
- Work boundary held: Earnest reads were metadata-only (file names, run-dir listings, worker
  stream event types); the cursor probe ran in /tmp, never in the work repo.

## Open (queued, operator to order)

1. Silent-worker watchdog (no output N min → kill + clear error)
2. History record for FAILED runs (today they vanish)
3. "Up to N workers" toast + real dispatched count
4. Codex agent-teams MCP via pane-scoped `-c mcp_servers` override
5. Operator runbook to the first Earnest PR: respawn workspace → Flywheel w/ PRD goal + claude
   harness → pytest gate verdicts → ship-mode auto-PR (employer-policy + gh-token caveats flagged)

---
*Completed: 2026-06-10 (early)*
