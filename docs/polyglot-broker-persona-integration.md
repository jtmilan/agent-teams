# REQUIRES-HUMAN-DESIGN — Fused polyglot expertise in the role persona (channel A)

**Status:** proposal / needs human design. **Do not auto-implement.**
**Author context:** paired with the `polyglot-broker` skill (channel-B, ships independently).
**Date:** 2026-07-11.

## The ask

Make a newly-spawned pane carry a *fused polyglot domain expert* (specialists from
`wshobson/agents`) — not just on its task, but in its **system-prompt persona**, so the expertise is
present from the first token regardless of what the task text says.

## Why this is human-design, not a skill

The persona is a **compile-time `&'static str` SSOT** and that is a deliberate security property, not an
accident:

- `core/roles/src/lib.rs:176-179` — *"STATIC SSOT: no untrusted goal text is templated in here (no
  injection vector — the persona is a compile-time constant)."*
- `roles::persona(role) -> &'static str` (`:179`); each arm wrapped by `guarded_persona!` (`:153-173`),
  which prepends the EARNEST guardrails + the C3 untrusted-data clause at compile time.
- Injection seam: `append_system_prompt_args` (`core/supervisor/src/lib.rs:251`, claude
  `--append-system-prompt`) and `inject_cursor_role` (`:1101`, cursor `.cursor/rules/agent-role.mdc`).

Any design that lets **runtime-fetched text** (a wshobson body, or task-derived domain signals) flow into
the persona:
1. **breaks the no-injection-vector lock** — the persona would no longer be a constant; untrusted
   upstream content (a network fetch, or task text) could reach the system prompt;
2. **crosses the a2a autonomy/security boundary** (`~/Memory/personal/decisions/2026-06-07-a2a-team-delegate-over-phase-b-mutations.md`)
   — the whole point of Option D is that agents never gain a new cross-pane write surface;
3. **allocates** — `persona()` is `&'static str` on purpose (no `String`, no ripple into supervisor
   call sites/tests). Returning owned/dynamic text is a signature change across the crate.

These are exactly the surfaces (auth-adjacent trust boundary, cross-service prompt flow) the EARNEST
guardrails and this repo's own `RiskClass::HumanDesign` say a human must design.

## A design that could pass review (sketch — for humans to accept/reject)

The safe shape keeps the persona **static and compile-time-vetted**, and adds *curated* domain variants
rather than runtime templating:

- **Option 1 — Compile-time fused persona variants.** Pre-fuse a small, fixed set of polyglot personas
  (e.g. `builder-backend-go-py`, `reviewer-security`) offline, review them like any source, and add them
  as new `AgentRole` variants (or a `role + flavor` tuple) whose `persona()` arms are still
  `&'static str` literals. No runtime fetch, no templating — the fusion happens at authoring time, the
  output is vetted Rust source. Preserves the injection-vector lock. Cost: a curated matrix, regenerated
  when wshobson updates.
- **Option 2 — Static domain-capability appendix, selected by an enum, not text.** Keep the behavioral
  persona as-is; add a compile-time `domain_appendix(DomainTag) -> &'static str` (also literals), and let
  the spawn path select a tag (`DomainTag::Go`, `::Python`, …) from a **closed enum**, never from free
  task text. The mapping task-text → `DomainTag` runs at the Coordinator layer (the `polyglot-broker`
  skill) and only ever yields a bounded enum value, so no untrusted string reaches the persona.

Both keep untrusted content OUT of the system prompt. **Option 2 is the smaller, safer step** and reuses
the broker skill's role+domain mapping for the selector.

## What the channel-B skill already delivers (so this may be unnecessary)

`polyglot-broker` injects the fused domain brief on the **task** channel (subtask / `seedPrompt` /
`team_send_input`). For most workloads that is sufficient: the pane gets the static role persona
(identity + guardrails) plus a domain brief on its first task. Channel A is only worth the core change if
you need the expertise resident across *every* turn independent of task text — decide that before building.

## Decision needed from a human

1. Is channel-A integration actually required, or is the channel-B broker enough?
2. If required: Option 1 (fused variants) or Option 2 (enum-selected static appendix)?
3. Who owns the curated persona matrix and its refresh when wshobson/agents changes?

Until these are answered, **no changes to `core/roles` / `core/supervisor` persona code.**
