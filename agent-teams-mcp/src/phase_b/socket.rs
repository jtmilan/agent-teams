//! Unix-domain socket — the net-new MCP→app mutation seam (analysis §2).
//!
//! There is **no external IPC seam today** except this one: the only OTHER path to
//! the app's `send_input` is the Tauri webview `invoke` bridge, which an external
//! process (the sidecar) cannot reach. Phase B adds a Unix-domain socket the **app
//! binds** and the **sidecar dials**.
//!
//! **SSOT (06-02).** The wire protocol ([`SocketRequest`]/[`SocketResponse`]/
//! [`response_code`]) and the path policy ([`socket_path`]/[`SOCKET_FILE`]) now live
//! in `agent_teams_core` (beside `registry_path`) so the **app-side binder** and the
//! **sidecar dialer** serialize the EXACT SAME definition and can never drift. This
//! module re-exports them and implements only the **sidecar-side** [`dial`] client.
//! The app-side `bind` + peer-cred(euid) check live in `app/src-tauri/src/lib.rs`.

#![allow(dead_code)] // Re-exports + the sidecar dial client.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use super::PhaseBError;

// Re-export the shared SSOT types so `mutations.rs` (and any reviewer) resolves the
// wire contract through the SINGLE definition in core, not a sidecar-local copy.
// `socket_path`/`SOCKET_FILE` are re-exported for contract completeness even though
// the sidecar resolves the path via `agent_teams_core` directly.
#[allow(unused_imports)]
pub use agent_teams_core::{response_code, socket_path, SocketRequest, SocketResponse, SOCKET_FILE};

/// How long the sidecar waits on the round-trip before giving up. The app handler
/// replies promptly (one lock + write); a hang means a wedged app, which we surface
/// as a transport error rather than blocking the MCP client forever.
const DIAL_TIMEOUT: Duration = Duration::from_secs(5);

/// Dial the app's mutation socket and round-trip one request (SIDECAR side).
///
/// Connects [`socket_path`], writes one JSON line, reads one [`SocketResponse`]
/// line. A socket that is **absent / refuses to connect** ⇒ the caller maps to
/// [`super::mutations::APP_NOT_RUNNING`] (the live app is required to mutate; reads
/// keep working app-independently). A connect that succeeds but then fails to
/// round-trip (timeout / malformed reply) surfaces as a distinct transport error.
///
/// Blocking std I/O: the tool wrapper runs this on a `spawn_blocking` thread so the
/// async runtime is never stalled by a single local client.
pub fn dial(socket: &Path, req: &SocketRequest) -> Result<SocketResponse, PhaseBError> {
    // Absent / refused ⇒ app-down. Any connect error is treated as "app not
    // running" so the tool returns the structured APP_NOT_RUNNING code.
    let mut stream = UnixStream::connect(socket).map_err(|_| {
        PhaseBError::Incomplete("socket::dial: app socket absent/unreachable (APP_NOT_RUNNING)")
    })?;
    // Bound the I/O so a wedged app can't block the client forever.
    let _ = stream.set_read_timeout(Some(DIAL_TIMEOUT));
    let _ = stream.set_write_timeout(Some(DIAL_TIMEOUT));

    // One request per line.
    let mut line = serde_json::to_string(req)
        .map_err(|_| PhaseBError::Incomplete("socket::dial: request serialize failed"))?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|_| PhaseBError::Incomplete("socket::dial: write failed (app gone mid-request)"))?;
    let _ = stream.flush();

    // Read exactly one reply line.
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader
        .read_line(&mut reply)
        .map_err(|_| PhaseBError::Incomplete("socket::dial: read failed/timeout"))?;
    serde_json::from_str::<SocketResponse>(reply.trim_end())
        .map_err(|_| PhaseBError::Incomplete("socket::dial: malformed app reply"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reexports_resolve_through_core() {
        // The shape comes from core; assert the re-export composes here.
        let req = SocketRequest::Focus { id: "w".into() };
        let s = serde_json::to_string(&req).unwrap();
        assert_eq!(s, r#"{"op":"focus","id":"w"}"#);
        assert_eq!(response_code::OK, "OK");
    }

    #[test]
    fn dial_on_absent_socket_is_app_not_running_not_panic() {
        // A socket that doesn't exist ⇒ connect refused ⇒ structured Incomplete
        // (the caller maps this to APP_NOT_RUNNING). Never panics.
        let nope = std::env::temp_dir().join("agent-teams-mcp-DEFINITELY-ABSENT.sock");
        let _ = std::fs::remove_file(&nope);
        let r = dial(&nope, &SocketRequest::Focus { id: "w".into() });
        assert!(matches!(r, Err(PhaseBError::Incomplete(_))));
    }
}
