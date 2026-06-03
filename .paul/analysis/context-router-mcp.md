---
title: "Context Router (MCP) — Grounded Implementation Analysis"
type: analysis
created: 2026-06-03
source: bridge/2026-06-03-121731/final.md (synthesized PRD)
method: 9-agent validate→critique→synthesize→verify workflow (verdict: ship-with-fixes)
audited-rev: working tree @ HEAD 4123dbd (cursor-resume fixes on main; tauri.conf.json version=0.1.3)
---

# Context Router (MCP) — Grounded Synthesis & Build Plan

*Every architectural claim checked against code at the working tree (HEAD `4123dbd`). Validates and right-sizes the bridge-synthesized PRD at `bridge/2026-06-03-121731/final.md`. Three stale claims from the raw synthesis are corrected inline (rmcp version, scheduler-absence wording, rev label).*

---

## 1. Executive recommendation

**Build it — but not first, and not in the five-phase shape final.md proposes.** The architectural bet is sound (the spine is real and Tauri-free), but final.md queue-jumps a **milestone-v2** epic ahead of two committed, unbuilt **milestone-v1** phases (05-02 Scheduler, 05-03 Voice — **no implementation exists**: no fn/struct for admission control or `runs.jsonl` in `core/`+`app/`; only doc/test/README mentions). Hold the line the product already holds: **finish the wedge before opening the protocol surface.**

**First move: neither MCP nor the Watch Wall — finish milestone v1.** Order: ship **v0.1.4** (cursor-resume fixes already on main) → **05-02 Scheduler** (429 admission) → **05-03 Voice** (speak-the-reply; the one BridgeMind-parity feature PRD §12 says to pull *earliest* because it composes with "an agent needs you"). Only then open the v2 protocol line. The Watch Wall (final.md §7) is a frontend-only companion that can slot in opportunistically; it is **not** the highest-leverage new capability and makes us interoperable with nothing — keep it as a parallel nicety, never the headline.

**When MCP does land, ship the smallest honest slice:** extract `compute_queue`+`QueueRow` into a new `agent_teams_core` crate, **unify the reason projection to `turn_end`/`rate_limit`** (kill the `format!("{:?}").to_lowercase()` bug that emits `turnend`/`ratelimit`), **add `since`** to the shared row, then expose **one read tool** `team_get_queue` over stdio via `rmcp`. That is the minimal value (the operator's own ranked queue inside their own MCP client, US-1) — slightly more than "serialize the existing function," because it carries the projection cleanup that must precede any golden-fixture work.

**Re-scope the epic from 5 phases to a 3-phase core:** A (read-only MCP) → B (mutations + IPC + auth) → C (Context Router: orchestrate/broadcast/handoff). **A→C is the entire native value.**

**Where BridgeMCP-compat lands: demand-gated, optional, last — or never.** Old Phase D (BridgeMind aliases / `teams.json` / cloud export) bets on a *third party's* ecosystem adoption and maps onto entities we don't have (`create_task` is admitted unsupportable — no persisted Task model). The headline user (US-1, operator in Cursor) is fully served by the **native** `team_get_queue` in Phase A. Reframe the feature's pitch from **"BridgeMCP-compatible interop"** to **"a local MCP server exposing your team state to your own MCP clients."** That is honest, shippable, and strategically stronger. Build the compat aliases only if a real BridgeMind user materializes. **Cut Kanban (old Phase E) outright** — the master PRD §12 already demotes it to "an alt view, never the pitch," and it is blocked on a Task model that doesn't exist.

---

## 2. Corrected fact base (so the PRD doesn't inherit errors)

These are the final.md claims that validation refuted or nuanced. Each is checked against code at the working tree.

**C-1 — "The core is dependency-free, clock-free, I/O-free" (final.md:97) is over-claimed.**
Accurate: `normalize()` (lib.rs:99) and `rank()` (lib.rs:158) are pure — clock-free (event time is passed in as `ev.at`, lib.rs:64) and I/O-free. But `discover()`/`current_states()`/`latest()` do filesystem reads (`fs::read_dir`/`read_to_string` in `watch.rs`). **Correct the PRD to: "normalize/rank are pure and offline-unit-testable; the discover/read layer is std-fs I/O."** FR-2/NFR-1 ("refresh on `events.jsonl` change") depends on that I/O layer.

**C-2 — "Single source of truth, zero changes to normalization" (FR-8/G5) is half-right.**
*Ranking is* genuinely single-source: `list_queue` (lib.rs:386) and the HUD timer both call `compute_queue` → `rank()`. **But the projection layer is already duplicated and the canonical copy is off-spec.** `compute_queue` (lib.rs:373-377) emits `state`/`reason` via `format!("{:?}", …).to_lowercase()`, which yields **`turnend`/`ratelimit`** — while the adapter binary hand-writes the correct `turn_end`/`rate_limit` (adapter.rs:155-156) and final.md's own §5.7 wire spec mandates `turn_end`/`rate_limit`. **Phase A must unify the projection to the underscore form before any golden-JSON fixtures freeze the buggy strings.** This is frontend-visible but not logic-breaking: `main.js` renders `r.reason` as a free-text label and branches only on `needs_human`, so `turnend`→`turn_end` changes displayed text, breaks no rail logic.

**C-3 — `QueueRow` has no `since` field, but §5.7/§5.8 require it.**
`QueueRow` (lib.rs:107-114) is `{id, harness, state, reason, needs_human}`. The upstream `AgentState.since` exists (lib.rs:74) and `rank()` already tie-breaks on it, so threading it through is free. **The shared row extracted in Phase A must add `since` up front**, or `team_get_queue` can't surface wait-time/tie-break.

**C-4 — `compute_queue` extraction is NEAR-ZERO invasive (less than "extract from Tauri" implies), with one real constraint.**
`compute_queue` (lib.rs:359) is *already* a pure free function: `fn compute_queue(state_root, live) -> Vec<QueueRow>` — no `AppState`, no `tauri::State`, no Tauri types in the body. Extraction = move a ~22-line fn + the `QueueRow` struct. **The one constraint:** `QueueRow` derives `Serialize` (lib.rs:107), so it **cannot** live in the zero-dep `state-adapter` crate without pulling in serde. It must go into the **new `agent_teams_core` / `core/mcp` crate** (the app already deps serde). `state-adapter` stays dep-free.

**C-5 — App-down read path cannot reproduce the in-app queue (FR-7 is approximate, not exact).**
`compute_queue` filters `current_states` by `live` = the in-process `Supervisor` HashMap keys (lib.rs:365/388), explicitly to hide stale event files from prior runs (D7, comment lib.rs:357-358). `events.jsonl` carries no liveness signal. So: **app-up** an MCP server reproduces the queue *exactly* only if it learns `live` from the app (workspace.json at spawn + IPC); **app-down** it is inherently approximate and may surface stale workspaces. final.md is honest about this (FR-7), but the `workspace.json`+liveness mitigation must ship **in the same phase as the read tool**, not be deferred.

**C-6 — Stale Cargo comment (REFUTED).**
`core/state-adapter/Cargo.toml:11-12` claims "Task 4 … adds serde_json + notify for the bin target." Both `[dependencies]` is empty and `watch.rs` hand-rolls a JSONL field extractor "so the crate stays offline-buildable." The bin is **std-only**. Fix the comment; it will mislead anyone sizing the MCP crate's deps.

**C-7 — `send_input` has no dead-pane gate (D30 still open).**
`send_input` (lib.rs:325-328) does `get_mut(&id) … sup.write(...)` with **no `is_alive()` check**, even though `Supervisor::is_alive()` exists (supervisor/lib.rs:345). Every MCP mutation (`team_send_input`/`handoff`/`broadcast`) inherits both the **`\n`-submits-TUI** invariant (one line + single trailing newline) and this **silent-write-to-dead-pane** bug — fix the gate on the mutation path in Phase B.

**Rust-MCP-SDK finding (load-bearing for §3/§4).**
The official Rust MCP SDK is **`rmcp`** (`modelcontextprotocol/rust-sdk`), tokio-based, shipping `rmcp-macros` for `#[tool]`-style handler generation and `TokioChildProcess`/stdio + Streamable-HTTP transports. **Version: 1.x (~1.7.0 as of mid-2026, with a published 1.x migration guide)** — *pin it and re-validate the `#[tool]`/transport API shape against current docs at build time; the raw synthesis cited a stale `0.16`.*
**Verdict — write the sidecar in Rust with `rmcp`, not TypeScript/Python.** The TS/Python MCP SDKs are more mature, but the deciding constraint is **FR-8/G5 single-source-of-truth**: a non-Rust sidecar would either re-implement `rank()` (violating the one invariant we must keep) or shell out to the `adapter` binary (extra process boundary + serialization seam + the projection-string drift again). `rmcp` rides the existing spine in-process with **zero ranking boundary** — `team_get_queue` calls the same extracted `compute_queue` the UI calls. The cost is honest: Phase A must stand up a **tokio runtime + serde + rmcp** in a **new crate** — real scaffolding, not "a thin serialize." "Thin head" is true of the *read logic*, not the *process*.

---

## 3. Right-sized implementation plan (mapped to releases)

**Version scheme (locked against ROADMAP + tauri.conf.json `0.1.3`):** `v0.1`/`v1`/`v2` are **milestone** labels (as PRD §11 and ROADMAP already use them); `v0.1.x`/`v0.2`/`v0.3` are **release tags**. Milestone v1 ("BridgeMind UX") is **in progress** — Phase 05 is 1/3 (HUD ✅; Scheduler + Voice remain). MCP is **milestone v2** ("Protocol + surfaces"). There is no `v1.0` release tag; "finish v1" means "complete the wedge milestone," shipped across releases.

### Track 0 — Finish milestone v1 (do this FIRST)

| Release | Deliverable | Key decision | Effort | Dep | Acceptance |
|---|---|---|---|---|---|
| **v0.1.4** | Ship cursor-resume fixes already on main | Cut the release; no new code | XS | — | Per-pane harness persists; mixed claude/cursor workspaces reopen |
| **v0.2 (05-02)** | **Scheduler** (429 admission) + **Session Run Log** built *with* it | Run log is the scheduler's substrate **and** a shared enabler — not a hard gate (in-memory admission suffices for one session since `state_root` is wiped on restart, lib.rs:753) | Scheduler ~1wk; run log S | — | N-session fan-out throttles on `rate_limit`; `runs.jsonl` records `loginId`/`queuedMs`/`throttledCount` |
| **v0.2 (05-03)** | **Voice** (speak-the-reply to top-of-queue) | On-device Whisper is the unknown; rides existing adapter | 1–2wk | adapter | Operator dictates an approval to the ⌘⇧J top agent |

**Session Run Log — placement and relationship to the Scheduler.** Build it **with 05-02**, as the scheduler's first consumer, **not** standalone and **not** as an MCP-Phase-A companion. final.md §8 overstates it as a hard prerequisite the scheduler "cannot land without" — that's wrong: `state_root` is wiped on startup and sessions don't survive restart (D7/D20), so a 429-admission controller runs fine on in-memory state for a single app session. The run log earns its slot because **three consumers** want it — Scheduler (`throttledCount`/`queuedMs`), session-history (context-loss pain #3), and later MCP/Kanban — so it's a cheap multi-consumer enabler, not a blocker. **Write `runs.jsonl` as a SIBLING of `state_root`** (mirror `default_registry_path()`'s `sr.parent().join(...)`, lib.rs ~96-105) so it survives the startup wipe (lib.rs:753). Effort S.

### Track 1 — Milestone v2: Context Router (MCP), opens only after Track 0

| Phase | Release | Deliverable | Key decision | Effort | Dep | Acceptance |
|---|---|---|---|---|---|---|
| **A — Read-only MCP** | v0.2/v0.3 | New `agent_teams_core` crate (extract `compute_queue`+`QueueRow`); **unify projection to `turn_end`/`rate_limit`**; **add `since`**; new `core/mcp` + `agent-teams-mcp` (stdio, `rmcp`); `team_get_queue`/`list_workspaces`/`get_workspace`; `workspace.json` at spawn (carries `live`); config docs | Rust+rmcp sidecar (single-source); read path off `events.jsonl`; app-down degrades to `APP_NOT_RUNNING` | **1–2wk** — *budget the tokio+rmcp+crate-extraction scaffolding, not "thin head"* | Track 0 done | External Cursor sees same order as ⌘⇧J within 2s; read path works app-down |
| **B — Mutations + auth** | v0.3 | **Net-new** Unix-domain IPC socket MCP→Tauri; `team_send_input`/`team_focus_workspace`; `mcp-config.json` + Settings UI; loopback HTTP; Keychain Bearer token; mutation gate; **`is_alive()` gate + `\n`-rule contract test** | De-risk the new attack surface FIRST: stdio+euid before HTTP+Keychain | **2–3wk** *(the real underestimate — socket+auth+transport+gate+UI, NOT 1–2wk)* | A | `send_input` hits correct *live* PTY; dead-pane write rejected; HTTP rejects bad Bearer |
| **C — Context Router** | v0.3 | `team_orchestrate`/`team_broadcast`/`team_handoff`; router config; optional `orchestration_id` in event meta | Wrap existing `orchestrate`/`bridge_synthesize`; preserve **preview-then-dispatch, never auto-dispatch** | 1–2wk | B | Handoff injects ≤`handoff_max_chars` as one line+`\n`, no PTY corruption; orchestrate matches Tauri shape |

**A→C delivers the entire native value: query the queue + route between agents.**

### CUT / DEFER (decisively)

- **CUT old Phase E (Kanban + UI).** PRD §12 already demotes it: *"parity w/ Vibe Kanban / Vibeyard — an alt view, never the pitch; the ranked Queue stays primary."* Blocked on a persisted Task model that doesn't exist (final.md §3.2), highest-effort (2–3wk), delivers parity not differentiation.
- **DEFER old Phase D (BridgeMCP-compat aliases / `teams.json` / cloud export) to demand-gated optional.** Bets on third-party adoption, maps onto entities we lack (`create_task` unsupportable, FR-9); US-1 is fully served by native `team_get_queue` in Phase A. Build the compat shim **only if a real BridgeMind user shows up.**
- **DROP the `v2.0-alpha…v2.3` labels** in final.md §6.4 — they skip a `v1.0` that doesn't exist as a tag. Re-anchor to the table above.
- **TRIM the framing, keep the content:** stop calling the MCP server "a thin protocol head / not a rebuild." The *reads* are thin; the rmcp/tokio runtime + new crate + IPC socket are real scaffolding.

---

## 4. Key technical decisions (grounded)

**1. `compute_queue` extraction boundary.** Move `compute_queue` (lib.rs:359) + `QueueRow` (lib.rs:107) into a **new `agent_teams_core` crate** that deps `serde` + `state_adapter`. The app's `list_queue` (lib.rs:386) and HUD timer become thin callers; the MCP binary becomes a third caller. **`state-adapter` stays zero-dep, sync, offline-testable (7 passing tests).** Constraint driver: `QueueRow: Serialize` (lib.rs:107) can't live in the dep-free crate. While moving it: replace `format!("{:?}").to_lowercase()` (lib.rs:373-377) with explicit match arms emitting `turn_end`/`rate_limit` (copy adapter.rs:141-159), and add `since: u64`.

**2. Sidecar + IPC design.** Read path: `agent-teams-mcp` → `discover(state_root)` → `normalize`+`rank` → JSON, **no app, no PTY** (the app-independent path). Mutation path: there is **no external IPC seam today** — the only entry to `send_input` (lib.rs:325) is the Tauri webview `invoke` bridge. So Phase B builds a **net-new Unix-domain socket** (`agent-teams-mcp.sock`, sibling of `state_root`); the app validates caller (peer-cred/euid on the UDS for stdio, token for HTTP) then calls the existing `send_input`/`orchestrate`/`broadcast`. **Note: Tauri's own IPC is the webview→Rust bridge and is NOT reachable by an external sidecar — it is not a transport option.** `live`-filter source: `workspace.json` at spawn (Phase A) + app liveness over the socket (Phase B). App-down → structured `APP_NOT_RUNNING`.

**3. MCP library choice.** **`rmcp` (official Rust SDK, tokio; pin current 1.x).** Chosen over more-mature TS/Python SDKs because single-source-of-truth (FR-8) forbids a second `rank()` and a non-Rust sidecar would re-implement it or shell out. Accept the tokio+serde scaffolding in the new crates only — never in `state-adapter`.

**4. Auth.** stdio (default): same-user local process; the meaningful peer-cred (euid) check belongs on the **mutation socket**, not the stdio reader (the read path has no app in the loop — it's just filesystem read access to `events.jsonl`). HTTP (opt-in, Phase B): loopback-only `127.0.0.1`, **validate `Origin`/`Host` (MCP spec — guards against DNS-rebinding from any local browser page)**, 256-bit Bearer in macOS Keychain, rotatable from Settings. Mutating tools: capability gate (`allow_mutations` or in-app confirm). **Preserve Model A / D9-D10: MCP notifies and routes, never silently auto-approves** — auto-approve empties the queue and kills the wedge.

**5. Testing.** Reuse the existing `normalize`/`rank` unit tests (no regression). New: integration tests over a temp `state_root`+synthetic `events.jsonl`; mock-socket contract tests for mutation allow/deny **and the `\n`-single-trailing-newline + dead-pane gate** (C-7); golden-JSON fixtures **only after** the projection is unified (else they freeze `turnend`/`ratelimit`). A deterministic zero-LLM mock harness (scripted hook lines) makes the whole queue→adapter→MCP path CI-testable.

---

## 5. Top risks & mitigations

| Risk | Mitigation |
|---|---|
| **Off-spec projection frozen into the wire contract** — `compute_queue` emits `turnend`/`ratelimit` (lib.rs:373-377), contradicting adapter.rs:155-156 *and* §5.7 | **Unify projection to `turn_end`/`rate_limit` in Phase A, before any golden fixture.** Highest-priority pre-build fix. |
| **`QueueRow` lacks `since`** (lib.rs:108) but §5.7/§5.8 need it | Add `since` to the extracted shared row up front; free (AgentState.since at lib.rs:74). |
| **App-down read returns a stale superset** — `events.jsonl` has no liveness signal; `live` is in-process (lib.rs:365) | Ship `workspace.json`+liveness **in Phase A**; FR-7 honestly returns approximate-app-down. Don't market US-6 as "identical to in-app." |
| **Persistence wipe** — startup wipes `state_root` (lib.rs:753) + sweeps orphan worktrees (lib.rs:60/750) | All durable files (`runs.jsonl`, `workspace.json`, any `teams.json`) as a **sibling of `state_root`** via `sr.parent()`. |
| **`send_input` gotcha** — raw bytes, `\n` submits; no `is_alive` gate (lib.rs:325) | Every MCP mutation = one line + single trailing newline + `is_alive()` gate; contract-test (Phase B). |
| **Mutation/IPC is the real underestimate** — net-new socket+auth+transport+gate+UI (no seam exists) | Re-budget Phase B to **2–3wk**; de-risk stdio+euid before HTTP+Keychain. |
| **3rd-party coupling (BridgeMCP-compat)** — bets on BridgeMind adoption; `create_task` unsupportable | Defer to demand-gated optional; ship native tools as the value. |
| **MCP ecosystem maturity** — `rmcp` younger than TS/Python SDKs; version moving (0.x→1.x) | Pin `rmcp`; start stdio-only; keep Phase A to one read tool; re-validate API at build. |
| **Opportunity cost** — MCP preempts wedge-completing Scheduler/Voice | Subordinate the whole epic behind Track 0; MCP opens only after milestone v1 is complete. |

---

## 6. READY-TO-PASTE master-PRD integration

### (a) §11 Roadmap — replace the v2 line (PRD.md:156)

> - **v2:** **Context Router (MCP)** — a *local* MCP server exposing the ranked queue + team state to your own MCP clients (Cursor/Claude Code/Codex), plus broadcast/handoff/relay primitives. Native-first; BridgeMCP-compat aliases are a demand-gated option, not the pitch. **Kanban + in-window editor stay deferred** (parity, blocked on a Task model). See §14 for the phased plan. **Gate: do not open the v2 line until milestone v1 is complete** (Phase 05 Scheduler + Voice remain).

### (b) §12 — elevate the BridgeMCP row (PRD.md:169)

> \| **BridgeMCP** — protocol layer \| a **local** MCP server (`agent-teams-mcp`) exposing queue/workspaces/status read-only, then mutation + Context Router (broadcast/handoff/relay) — the deferred **Context Router**, realized. Rides the extracted `compute_queue`/`rank()` core; serves your *own* MCP clients. \| v2 \| **Native interop is the value, not BridgeMind-compat.** BridgeMCP-shaped aliases are an optional shim (no persisted Task model → `create_task` unsupportable). Detailed plan: **§14**. \|

### (c) NEW §14 — append to PRD.md

```markdown
## 14. Context Router (MCP) — phased plan (milestone v2)

Realizes the deferred Context Router (§4/§11/§12) as a **local MCP server** on the existing
state-adapter spine. **Pitch:** expose *your* team state to *your* MCP clients — not
BridgeMind interop. **Gate:** opens only after milestone v1 is complete (Phase 05 Scheduler
+ Voice). MCP is v2; the wedge ships first.

**Why it rides the spine (verified).** `compute_queue` (src-tauri/lib.rs:359) is already a
pure free function — no Tauri types — and ranking is single-source (`list_queue` + HUD both
call `rank()`, lib.rs:158/386). Extraction = move a ~22-line fn + `QueueRow` into a new
`agent_teams_core` crate. `state-adapter` stays zero-dep; serde/tokio/`rmcp` land only in the
new crates.

**Two spine fixes Phase A must carry (not optional):**
- **Unify the reason projection.** `compute_queue` emits `turnend`/`ratelimit` via
  `format!("{:?}").to_lowercase()` (lib.rs:373-377) — off-spec vs the adapter binary
  (`turn_end`/`rate_limit`, adapter.rs:155-156). Fix before any golden fixture.
- **Add `since`** to the shared row (`QueueRow` lacks it, lib.rs:108; `AgentState.since`
  exists, state-adapter/lib.rs:74) for wait-time/tie-break over MCP.

**Library:** `rmcp` (official Rust MCP SDK, tokio; pin current 1.x). Rust — not a TS/Python
sidecar — because single-source-of-truth forbids a second `rank()`; `rmcp` keeps ranking
in-process.

| Phase | Release | Delivers | Acceptance |
|---|---|---|---|
| **A — Read-only MCP** | v0.2/v0.3 | new `agent_teams_core` (extract + unify projection + add `since`); `agent-teams-mcp` stdio via `rmcp`; `team_get_queue`/`list_workspaces`/`get_workspace`; `workspace.json` at spawn | External Cursor sees same order as ⌘⇧J ≤2s; read path works app-down |
| **B — Mutations + auth** | v0.3 | net-new Unix-domain socket MCP→Tauri; `team_send_input`/`focus`; `mcp-config.json` + Settings UI; loopback HTTP (Origin/Host-validated); Keychain Bearer; `is_alive` + `\n`-rule gate | mutation hits correct *live* PTY; dead-pane write rejected; HTTP rejects bad Bearer |
| **C — Context Router** | v0.3 | `team_orchestrate`/`team_broadcast`/`team_handoff` wrapping the in-app Bridge backend; preview-then-dispatch preserved | handoff injects as one line+`\n` without corrupting PTY; orchestrate matches Tauri shape |

**Cut / deferred.** Kanban (parity per §12; blocked on a Task model) — **cut**. BridgeMCP-compat
aliases / `teams.json` / cloud export — **deferred, demand-gated** (build only if a real
BridgeMind user appears).

**Invariants (must hold).** Single-source ranking (one `rank()`); read path app-independent off
`events.jsonl`, mutations route over IPC to the running app; `state-adapter` stays zero-dep;
all durable files are **siblings of `state_root`** (startup wipes it, lib.rs:753); Model A —
MCP notifies/routes, never auto-approves; `send_input` is one line + single trailing newline.

**Supporting infra: Session Run Log.** Durable `runs.jsonl` (sibling of `state_root`) built
**with the Phase 05-02 Scheduler** as its first consumer (`loginId`/`queuedMs`/`throttledCount`);
also serves session-history (pain #3) and later MCP/Kanban. Not on the approval path → no wedge
risk. Effort S.
```

---

## 7. Open decisions for the user (human-only calls)

1. **Sequencing gate — accept subordinating MCP behind milestone v1?** This analysis says finish 05-02 Scheduler + 05-03 Voice before opening the v2 line. final.md's "ship read-only MCP first (1–2wk)" would reverse that. Product-priority call: ambient-control loop (wedge) vs. external-interop plumbing first.

2. **Is BridgeMCP-compat worth anything to you, ever?** The native tools deliver the whole value. The compat aliases only matter if *you* (or a known user) run agents already configured against hosted BridgeMCP and want to repoint them locally. If never → **cut** old Phase D entirely rather than "defer."

3. **Solo-project velocity vs. the IPC/auth surface in Phase B.** Phase B is the real 2–3wk underestimate and the only net-new attack surface. For a solo tool, want HTTP+Bearer at all, or is **stdio-only + euid trust** sufficient forever (drops ~half of Phase B)?

4. **Ship the projection fix (`turnend`→`turn_end`) now or with Phase A?** It's a verified bug in the canonical in-app path today (lib.rs:373-377), independent of MCP. Could land as a tiny correctness fix in v0.1.4/v0.2 to de-risk Phase A. Frontend impact is cosmetic (a displayed label).

5. **Watch Wall — companion now, or hold?** Frontend-only, rides `rank()`, no spine change, independently valuable for the "convoy stall." Competes for the same solo bandwidth as Track 0. Parallel with the Scheduler, or hold until after MCP?

---

**Evidence base:** all file:line references verified against the working tree (`compute_queue` lib.rs:359/373-377; `QueueRow` lib.rs:107-114; `send_input` lib.rs:325-328 no `is_alive`; wipe lib.rs:753; `default_registry_path` ~lib.rs:96-105; `rank`/`AgentState.since` state-adapter/lib.rs:158/74; adapter projection adapter.rs:141-159; Cargo.toml:11-12 stale comment; ROADMAP milestone-v1 in progress, Phase 05 1/3; tauri.conf.json version=0.1.3). **Method:** 9-agent validate→critique→synthesize→verify workflow, verdict ship-with-fixes.

**Sources:** rmcp — crates.io / modelcontextprotocol/rust-sdk · BridgeMind docs (docs.bridgemind.ai) · Agent Teams PRD §4/§11/§12, .paul/ROADMAP.md, core/state-adapter, app/src-tauri.
