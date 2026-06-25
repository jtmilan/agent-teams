//! `agent_teams_core` — pure, headless core for the `ade` CLI.
//!
//! Phase 0 (extraction spike): lift the *already-pure* functions out of the
//! agent-teams Tauri app (`app/src-tauri/src/lib.rs`) into a GUI-free crate so a
//! thin `ade` binary, the Tauri app, and the MCP sidecar can all consume one core.
//!
//! **Invariant (to be CI-asserted): this crate must NOT reference Tauri
//! `AppHandle`/`AppState`.** A `grep AppState|AppHandle` over `crates/core/src`
//! must return zero hits — that is the de-risk gate for the whole port
//! (see `docs/DESIGN-2026-06-24-ade-headless-cli.md`, §"Single biggest risk").
//!
//! Extraction status (source line refs are into agent-teams `app/src-tauri/src/lib.rs`):
//! - [x] `model::resolve_headless_model`  — extracted + 2 tests (~L3821). Proof of the pure boundary.
//! - [ ] `orchestrate::orchestrate_sync`  — TODO P0 (~L2129; needs `PaneCtx`/`Dispatch`/`Orchestration` + `build_orchestration_prompt` ~L1893).
//! - [ ] `synthesize::synthesize_core`    — TODO P0 (~L11878; pure today, but folds run-dir I/O).
//! - [ ] `flywheel::flywheel_push_and_pr` — TODO P1 (~L9815; push integ branch + `gh pr create`).
//! - [ ] `runctx::RunContext`             — TODO P0 (own 100% of run state; AppState fields → owned struct; RAII `Drop` cleanup).

pub mod model;
pub mod orchestrate;
pub mod synthesize;
pub mod flywheel;
pub mod runctx;
pub mod worker;
pub mod apply;
pub mod runlog;
pub(crate) mod gitutil;
pub(crate) mod gitwt;
