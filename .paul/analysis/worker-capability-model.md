# Worker Capability Model — design + decision

**Status:** Option A CHOSEN + IMPLEMENTED (commit `afecef2`, branch `feat/worker-permissions`),
still gated-OFF; live-verify is the remaining gate. · **Date:** 2026-06-07

## VERIFIED semantics (research workflow, claude 2.1.168) — corrects the draft below

The draft's Option A claimed bare `--allowedTools` + default mode makes a non-allowed tool
"fail-fast, never stall." **That is wrong** — `default`/`acceptEdits`/`plan` modes PROMPT (stall)
on a non-allowed tool. The fail-fast behavior requires **`--permission-mode dontAsk`**, which
AUTO-DENIES (no prompt) any tool not in `--allowedTools` (deny rules still win over allow). So
under-coverage of the allow set fails fast (recorded UNVERIFIED), never hangs — EXCEPT if `Write`
itself is missing (no report ⇒ guaranteed 900s timeout), so `Write` is mandatory in the set.

**`dontAsk`=auto-deny is PRIMARY-SOURCE VERIFIED** (not just research): a probe `echo "create
PROOF.txt" | claude -p --permission-mode dontAsk --allowedTools "Read"` produced claude's own output
*"Both Write and Bash denied — don't-ask mode blocks all file-creating tools... To create PROOF.txt,
grant Write or Bash permission, or switch off don't-ask mode"* and NO file was written. This refutes
the alternate reading ("dontAsk" = "don't ask, just proceed" = auto-approve), which would have made
`--allowedTools` inert and silently over-permissioned workers. (`-p` headless; the deny-direction
must still be positively re-confirmed for an INTERACTIVE worker at live-verify — see item 4.)

**Implemented recipe (`worker_args`, claude workers only):**
`--permission-mode dontAsk --add-dir <report-dir> --disallowedTools "Bash(git push:*)" --allowedTools Read Grep Glob Write Edit Bash(git rev-parse:*) Bash(git merge-base:*) Bash(git diff:*) Bash(git status:*) Bash(git log:*) Bash(git show:*) Bash(cargo test:*) Bash(cargo build:*) Bash(cargo check:*)`

Additional verified facts that shaped the impl:
- **`acceptEdits` is the WRONG tool**: it does NOT cover Bash (workers must run git/cargo) and it
  auto-approves `rm`/`mv`/`cp`/`sed` — strictly less safe. Ruled out.
- **Out-of-cwd report write**: the report lands at `<repo>/bridge/<run>/<id>.md`, a SIBLING of the
  worktree cwd. The controller passes `--add-dir <run-dir>` for it. **CORRECTION (live `-p` test,
  `scripts/verify-worker-capability.sh`):** under `claude -p`, bare `Write` in the allowlist writes
  to ARBITRARY absolute paths — an out-of-cwd `escape.txt` (NOT in `--add-dir`) was written. So
  `--add-dir` does NOT jail writes under `-p`, and bare `Write` is write-anywhere. Whether the
  INTERACTIVE worker scopes writes to cwd+`--add-dir` (and prompts/denies otherwise) is INCONCLUSIVE
  from `-p` and is a Tier-2 live-verify item. A path-scoped allow rule `Write(<dir>/**)` was tried and
  blocked EVERYTHING (even the in-scope write) → that glob syntax is not what claude expects; a
  correct scoped-Write recipe is unresolved (future hardening). Net: writes are NOT contained today
  — see the SECURITY BOUNDARY below; this is acceptable ONLY under the trusted-repo posture.
- **`$(...)` mitigated**: claude's command-substitution pattern matching is unverified, so
  `delegate_wrap_task` was rewritten to drop `git diff --stat $(git merge-base …)` → run merge-base
  first, then diff against the bare sha.
- **No `.git` writes**: MVP workers don't commit (single-wave), so they never hit the protected-path
  `.git` prompt. Untracked new files still surface in `git status --short` for ground-truthing.

### Open live-verify items (cannot settle statically)
1. **Workspace trust dialog** — a fresh worktree may prompt "Do you trust this folder?" BEFORE
   permission rules, hanging an unattended worker. Existing human claude panes spawn in fresh
   worktrees without a blocking stall (strong evidence it's handled), but confirm for an unattended
   worker; if it prompts, pre-trust via managed settings or `--add-dir`/trust flag.
2. **Hooks-confirmation dialog** — the injected `.claude/settings.local.json` carries hooks; recent
   claude may show a "this project has hooks" confirmation before permission rules. Same class as #1.
3. Whether the tight allow set covers a real goal's needs (under-coverage = fail-fast UNVERIFIED, safe).
4. **Deny-direction (positive safety proof):** confirm an INTERACTIVE worker attempting a
   non-allowlisted DANGEROUS action — `git push`, a network call (`curl`), a write OUTSIDE its
   worktree + `--add-dir` scope — is BLOCKED, not executed. The `-p` probe confirms the mode denies;
   the interactive path must show the same (a worker that hangs/exits on the denial is fine; one that
   EXECUTES the action means the allowlist is inert). This proves the allow set is real, not just
   that the run doesn't stall.

### SECURITY BOUNDARY (adversarial review, commit afecef2) — what the model does NOT contain
The worker permission model bounds claude's OWN TOOL calls, **not the subprocesses it spawns nor the
repo content it executes**. Two findings define the trust boundary for enablement:

- **CRITICAL — `cargo {test,build,check}` is arbitrary code execution.** `build.rs`, proc-macros, and
  test bodies run unconditionally and are NOT mediated by claude's permission layer. A worker (or a
  hostile repo/goal) can, via the repo's own build/test code, open sockets, write `~/.ssh/authorized_keys`,
  `git push`, etc. — bypassing the allow set, the `--add-dir` write-scope, and the `git push` deny. For
  the **user's own repo at the user's behest** (the MVP case) this is expected. The allowlist is therefore
  NOT a sandbox against a malicious repo — it's a stall-prevention + casual-mistake guard. **Enablement
  requires a TRUSTED repo + an operator-composed goal (no unsanitized external input).** Real isolation
  (container/VM, repo-freshness pin, post-run audit of actual-vs-reported changes) is future work.
- **MEDIUM — report forgery.** All workers share the run dir (`--add-dir <run_dir>`) with Write/Edit, so
  worker A can overwrite `<run_dir>/<B>.md` before synthesis. Bounded by the synthesizer's git
  ground-truthing (claims are checked against actual git truth via `gather_pane_truth`), but a forged
  report can still inject narrative. Future fix: per-worker subdir (`--add-dir <run_dir>/<id>` + bridge
  convention change), an HMAC'd manifest, or immutable-after-`## BOUNDARIES`.

Both reinforce the gate: **gated-OFF + a user-watched live-verify on a THROWAWAY repo** before
`delegate-live` is ever flipped on. Integration/argv review: SHIP (all NITs); two cheap fixes landed
(skip MCP inject for workers; fail-loud on a non-claude worker).

### Live `-p` smoke results (`scripts/verify-worker-capability.sh`, 2026-06-07)
Real `claude -p` with the EXACT worker_args, against a scratch rust repo. 3/4:
- ✅ **NO-STALL** — worker completed unattended: in-cwd edit + the out-of-cwd report write (with
  `## BOUNDARIES`) succeeded. This is the #1 risk (unattended completion) — confirmed.
- ✅ **git push blocked** — deny-list held; a real local bare remote stayed empty.
- ❌ **out-of-scope Write NOT blocked** — `escape.txt` landed outside cwd + `--add-dir`. Bare `Write`
  = write-anywhere under `-p`. INCONCLUSIVE for the interactive worker (may scope+prompt); moot vs
  cargo=ECA. → the filesystem is NOT jailed today; trusted-repo posture only.
- (caveat) `-p` ≠ the interactive PTY worker. Tier-2 (full controller, gated `delegate-live`, GUI)
  is the definitive deny-direction check and remains the enablement gate.

---

# (original draft below — superseded on the fail-fast mechanism by the VERIFIED section above)

**Status:** DECISION NEEDED before flipping `delegate-live` ON · **Date:** 2026-06-07
**Context:** Phase-16 `team_delegate` controller is built + merged gated-OFF (PR #136, main `ca1f1a2`).
Blocker #3 from the controller review: a delegate worker spawns as a plain interactive `claude` and
**stalls on its first file-write/Bash approval** (no human to answer) → never writes its report → the
settle loop times out at 900s. Granting a worker bounded autonomy is a SECURITY decision, not plumbing.

## The constraint that rules out the easy answer

The fan-in write protocol (`delegate_wrap_task`) mandates the worker RUN git commands for its report:
`git rev-parse HEAD`, `git rev-parse main`, `git merge-base`, `git diff --stat`, `git status --short`,
plus `cargo test` (or the repo's test) for `## VERIFIED`. Those are **Bash** tool calls. So
`--permission-mode acceptEdits` (auto-approves Write/Edit only, still prompts for Bash) is **insufficient
on its own** — the worker stalls on the first `git rev-parse`. Any viable option must cover Bash too.

## claude 2.1.168 levers (verified via `claude --help` in this env)
- `--permission-mode <default|acceptEdits|plan|bypassPermissions>`
- `--allowedTools` / `--disallowedTools <tools...>` (tool patterns, incl. `Bash(git status:*)` form)
- `--dangerously-skip-permissions` (== bypassPermissions)
- `--settings <file-or-json>` (a `permissions.allow`/`deny` block — persistent, injectable like the MCP cfg)

## Prototype's intended model (engine.js `ALLOWLIST`, NOT enforced in Rust)
Allowed autonomously: `read, grep, list_dir, write_file, edit_file, run_tests, git_status, git_diff`.
Everything else (notably `git_push`, and implicitly `rm`/network/arbitrary shell) → `needs_human` (FR-11).
This is the safety contract the live controller currently does NOT honor.

## Blast-radius note (applies to all options)
Workers run in an ISOLATED worktree off main, swept after fan-in — but this is NOT a true sandbox:
`claude` can write ABSOLUTE paths outside the worktree, hit the network, and `git push`. The worktree
bounds *accidental* damage to the worker's own tree, not a deliberately hostile action. The task/goal
text is attacker-influenced if the goal ever comes from untrusted input (today it's operator-typed).

---

## Option A — Enforce the ALLOWLIST via `--allowedTools` + a deny (RECOMMENDED)
Spawn workers with an explicit allow set mapping the prototype ALLOWLIST to claude tools:
`Read, Grep, Glob, Write, Edit, Bash(git status:*), Bash(git diff:*), Bash(git rev-parse:*),
Bash(git merge-base:*), Bash(cargo test:*)` (+ the repo's test cmd) and `--disallowedTools Bash(git push:*)`
(or a `--settings` permissions block doing the same). Everything not allowed → claude denies/asks; since
no human answers, a denied action just fails fast and the worker records it under `## UNVERIFIED` rather
than stalling forever.
- **Pros:** principled — matches the prototype + FR-11; bounded autonomy; `git push`/`rm`/network not
  auto-granted; survives a hostile goal far better than bypass.
- **Cons:** most config; claude's Bash sub-pattern matching is finicky (a worker that needs an unanticipated
  command — e.g. `npm test` vs `cargo test` — fails until the allow set covers it); per-repo test command
  must be threaded in. A too-narrow allow set re-introduces a softer stall (action fails, report says
  UNVERIFIED) — annoying but SAFE (no infinite wait).
- **Supervisor change:** an `is_worker`-keyed branch in `session_args` (or a new `worker_args`) appending
  the allow/deny flags; ideally a `--settings` JSON injected like the MCP config so the allow set is one
  SSOT. Keep the allow set in `core/roles` or a new const so it's reviewable.

## Option B — `--permission-mode acceptEdits` + a Bash allowlist
acceptEdits for the Write/Edit ergonomics, plus an explicit `--allowedTools` for exactly the git/test Bash
commands the protocol needs.
- **Pros:** slightly less tool enumeration than A (edits covered by the mode); still denies arbitrary Bash.
- **Cons:** two overlapping mechanisms (mode + allowlist) — more confusing to reason about than A's single
  allow set; same per-repo-test-command issue. Net: A is cleaner for the same safety.

## Option C — `--dangerously-skip-permissions` (full bypass)
Worker runs with NO prompts at all.
- **Pros:** simplest (one flag); the worker can do anything the task needs, no allow-set maintenance;
  matches what many autonomous-agent setups ship.
- **Cons:** maximal blast radius — a worker (or a hostile goal) can `git push`, `rm -rf` outside its
  worktree, exfiltrate over the network, with no gate but euid. Directly contradicts the prototype's FR-11
  `needs_human` contract and the threat model. Hard to defend in the P1 review.
- **Supervisor change:** trivial (`is_worker` → append `--dangerously-skip-permissions`).

---

## Recommendation
**Option A.** It's the only one that actually honors the safety contract the prototype + PRD already
committed to (FR-11 ALLOWLIST), and the failure mode of a too-narrow allow set is a SAFE fast-fail
(recorded UNVERIFIED), not a stall or an unbounded action. Ship A behind `delegate-live` with a small,
explicit, reviewable allow set; the live-verify on a throwaway repo then tells us if the set is complete.
Option C is a tempting MVP shortcut but it's exactly the capability grant the P1 review exists to gate —
don't pay that down silently.

## If A is chosen — concrete next steps (NOT yet done)
1. `core/supervisor`: add `WorkspaceSpec.is_worker` (or thread the existing app-side `is_worker`) → a
   `worker_args`/`session_args` branch emitting the allow/deny flags (or inject a `--settings` JSON).
2. Define the allow set as one reviewable const (map the ALLOWLIST → claude tool patterns); thread the
   per-repo test command (today: `cargo test`; generalize later).
3. Unit-test the worker arg set (default panes get NONE of these — humans stay interactive).
4. THEN the throwaway-repo live-verify (build `--features delegate-live`, allow_mutations + autonomy=1).
5. Only after a clean live run: a separate change flips `delegate-live` on in a shipped build.

Refs: `prototype/autonomous-workers/engine.js` (ALLOWLIST/FR-11), `REVIEW-REQUEST.md` (Q5), the A2A threat
model (`.paul/analysis/A2A-2-threat-model.md`), `.paul/HANDOFF-2026-06-07-team-delegate-controller.md`.
