//! `agent-teams-daemon` binary — Sub-build 1 STUB.
//!
//! The launch mechanism (launchd socket-activation vs. double-fork) is an
//! UNRESOLVED blocking checkpoint (`.paul/phases/08-daemon/08-01-PLAN.md`). Until
//! it is settled, this entry point only announces that and exits — it never drives
//! a `launch::LaunchMechanism` (whose `acquire_listener` is a gated `todo!()`).

fn main() {
    eprintln!(
        "agent-teams-daemon: launch mechanism unresolved \
         (launchd-vs-double-fork, see 08-01-PLAN); skeleton only, exiting."
    );
    std::process::exit(0);
}
