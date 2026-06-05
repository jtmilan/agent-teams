---
title: "Sidecar loopback-HTTP dial — threat model & verify-before-send spec"
type: analysis
created: 2026-06-05
phase: 06-mcp-context-router
gates: phase-b-sidecar-http-dial
method: read-only code audit + 06-04 deferred-item analysis
audited-rev: main @ ff8e844 (v0.4.1 HTTP listener shipped; sidecar dial NOT implemented)
status: gates-build
---

# Sidecar loopback-HTTP dial — threat model

**Purpose:** Security homework that **must pass** before implementing the deferred Phase-B sidecar HTTP dial ([06-04-SUMMARY.md](../phases/06-mcp-context-router/06-04-SUMMARY.md) deferred item). The v0.4.1 app **listens**; the sidecar **only dials UDS today**. Sending the Bearer to the wrong TCP peer is the primary new failure mode.

**Scope:** Read-only analysis. **No code changed.** This document is the merge gate for `agent-teams-mcp` HTTP transport + any server-side **identity challenge** endpoint required by verify-before-send.

**Out of scope:** Keychain hardening (D47), Model-A approval-token blocklist, header-read idle timeout on the listener (06-04 residual LOW items).

---

## 1. What exists today (grounded)

| Layer | Shipped? | Location | Notes |
|-------|----------|----------|-------|
| App HTTP listener | Yes (opt-in) | `app/src-tauri/src/lib.rs:2675–2736` `spawn_http_listener` | Binds `127.0.0.1:0` only when `McpConfig.http_enabled` |
| Per-request gate | Yes | `app/src-tauri/src/lib.rs:2595–2666` `serve_http_request` | POST → Host → Origin → Bearer → body → `handle_socket_request` |
| Token at rest | Yes | `HTTP_TOKEN_FILE`, `http_token_path`, `ensure_http_token` / `write_token_file_0600` | 32 B CSPRNG → 64-char hex, **0600**, unlink-before-create |
| Port discovery file | Yes | `HTTP_PORT_FILE`, `http_port_path`, write at bind | Sibling of `state_root`; **0644** (port not secret — 06-04 lens 2) |
| Pure validators (SSOT) | Yes | `core/mcp/src/lib.rs:517–612` | `http_host_allowed`, `http_origin_allowed`, `bearer_token_matches`, `constant_time_eq` |
| Sidecar mutation dial | UDS only | `agent-teams-mcp/src/phase_b/socket.rs:43–90` `dial_op` | `UnixStream::connect(socket_path)` — **no TCP, no Bearer on wire** |
| Sidecar config read | Yes | `agent-teams-mcp/src/main.rs:289`, `read_mcp_config(&state_dir)` | Checks `allow_mutations` before dial; does **not** read `http_enabled` yet |
| Deferred | **Sidecar HTTP dial** | 06-04-SUMMARY §Deviations | “Must verify it's talking to OUR listener before sending the Bearer; stale-port caveat” |

**Security model shift (06-04 D47):** On UDS, **peer euid** is load-bearing (`app/src-tauri/src/lib.rs:2054–2099`, `getpeereid`). On loopback TCP, euid is gone — **0600 token file + Host/Origin + Bearer** replace it (`core/mcp/src/lib.rs:451–506`, `app/src-tauri/src/lib.rs:18–19`).

---

## 2. Threat model — loopback TCP

All threats assume **same-machine, same-user** attacker model (malware, compromised local process, or operator mistake). Loopback is not user-scoped; any local process may connect to `127.0.0.1:<port>`.

### T1 — Wrong listener (port squatter)

**Scenario:** Sidecar reads port `P` from `agent-teams-mcp-http.port`, opens `127.0.0.1:P`, sends `Authorization: Bearer <secret>`. Process **B** (not Agent Teams) bound `P` first.

**Impact:** Bearer exfiltration to attacker-controlled HTTP server; full mutation surface if B forwards or logs the header.

**Likelihood:** Medium after app crash (stale port file) or TOCTOU between port read and connect.

**Current mitigation:** None on dial path — dial does not exist. Server-side gates do not help if the client talks to the wrong server.

### T2 — Stale port file (stale-port caveat)

**Scenario:** App bound port `P1`, wrote port file, then exited without removing the file (crash, kill -9). OS reassigns `P1` to another service. Port file still says `P1`.

**Impact:** Same as T1 — dial targets wrong listener.

**Partial hygiene today:** When `http_enabled` is false at startup, app **removes** stale port file (`app/src-tauri/src/lib.rs:2678–2684`). No removal on crash while `http_enabled` remains true; no freshness metadata in the port file.

### T3 — Port squat between bind and dial (TOCTOU)

**Scenario:** App publishes `P` in port file. Before sidecar connects, app dies; squatter binds `P` (if still in TIME_WAIT / SO_REUSEADDR window or if squatter races ephemeral reuse).

**Impact:** T1 again.

**Note:** Ephemeral ports reduce but do not eliminate reuse; stale file makes this worse.

### T4 — DNS rebinding (browser-origin)

**Scenario:** Malicious page tricks a browser into POSTing to loopback with attacker-chosen Host/Origin.

**Impact on sidecar dial:** Low — sidecar is not a browser. **Mitigation already on server:** strict Host/Origin validators (`core/mcp/src/lib.rs:517–565`, tests `980–1026`).

**Sidecar obligation:** Send the **same** Host/Origin the server expects (§5).

### T5 — Token file readable by same user

**Scenario:** Attacker reads `agent-teams-mcp-http.token` (0600 — same user can read).

**Impact:** Expected same-user trust boundary (06-04 lens 2 PASS). Not fixed by verify-before-send; out of scope for “wrong listener.”

### T6 — Bearer on wire after wrong-server confirmation failure

**Scenario:** Naive dial sends Bearer on first POST without identity proof.

**Impact:** T1 realized. **This is the deferred dial bug class 06-04 explicitly blocked.**

### Threat summary

| ID | Threat | Dial must |
|----|--------|-----------|
| T1 | Non-ours listener on `127.0.0.1:P` | **Verify identity before Bearer** (§3) |
| T2 | Stale `agent-teams-mcp-http.port` | **Freshness checks** (§4) |
| T3 | TOCTOU squat | Challenge + short timeout; prefer UDS when available |
| T4 | Rebinding via wrong Host/Origin | Send pinned Host/Origin (§5) |
| T6 | Bearer-first dial | **Forbidden** — abort if verify fails |

---

## 3. Verify-before-send protocol (normative spec for Phase-B build)

**Invariant:** The sidecar MUST NOT send `Authorization: Bearer <token>` until it has **cryptographic proof** that the TCP peer is the Agent Teams HTTP listener that holds **the same** at-rest token the sidecar read from `http_token_path`.

**Why a server change is required:** Today `serve_http_request` requires Bearer **before** the body is read (`app/src-tauri/src/lib.rs:2627–2636`). A probe that sends a JSON body without Bearer never reaches handler logic. Phase B must add a **pre-Bearer identity challenge** path on the same listener (mirrors gate order for Host/Origin only).

### 3.1 Discovery phase (local, no network secret)

Execute in order; **fail closed** on any step (`PhaseBError` / do not dial mutations):

1. **Config gates**
   - Read `read_mcp_config(state_dir)` (`core/mcp/src/lib.rs:488–496`).
   - Require `allow_mutations == true` (existing sidecar UX gate, `agent-teams-mcp/src/main.rs:289`).
   - Require `http_enabled == true` for HTTP transport (new — parallel to app bind gate `spawn_http_listener:2677`).
   - If UDS socket exists and connects: **prefer UDS** (`dial_op` path) — stronger euid gate, no Bearer on wire. HTTP dial is fallback when UDS absent and HTTP enabled.

2. **Read sibling files** (paths SSOT: `http_token_path`, `http_port_path`, `core/mcp/src/lib.rs:268–277`)
   - Token: read `agent-teams-mcp-http.token`; verify mode **0600** (reject looser — mirror `ensure_http_token:2556–2560`).
   - Reject empty token (matches `bearer_token_matches` empty-expected rule, `core/mcp/src/lib.rs:582–584`).
   - Port: parse `agent-teams-mcp-http.port` as `u16`; reject missing/malformed.

3. **Freshness / stale-port caveat** (§4) — must pass before TCP connect.

4. **App-up corroboration (recommended)**
   - `read_registry(state_dir)` → `agent-teams-live.json` sibling (`core/mcp/src/lib.rs:203–216`).
   - Absent registry ⇒ treat as app-down; **do not** HTTP-dial for mutations (return `APP_NOT_RUNNING` — same as UDS absent socket, `socket.rs:65–67`).

### 3.2 Identity challenge (network, **no Bearer**)

**Request**

- `POST http://127.0.0.1:<port>/` (tiny_http has no path routing — same listener)
- Headers (mandatory):
  - `Host: 127.0.0.1:<port>` — must pass `http_host_allowed(Some(...), port)` on server
  - `Origin: http://127.0.0.1:<port>` — passes `http_origin_allowed` (browser-parity; sidecar sends explicitly)
  - `Content-Type: application/json`
  - **No** `Authorization` header
- Body (JSON):
  ```json
  {"op":"identity_challenge","nonce":"<64 hex chars = 32 random bytes>"}
  ```
- Body cap: ≤ 512 B (well under `HTTP_MAX_BODY_BYTES` 64 KiB, `app/src-tauri/src/lib.rs:2492`).

**Server handling (new code — Phase B)**

Insert **after** Host + Origin, **before** Bearer in `serve_http_request`:

- If body parses as `identity_challenge` with valid nonce (32 bytes hex, no interior whitespace):
  - Compute `mac = HMAC-SHA256(key = token_bytes_from_file, message = nonce_bytes)` (key = hex-decoded token file contents).
  - Respond `200` `{"ok":true,"mac":"<hex>"}` — **never** echo token or nonce in logs.
- Else continue existing Bearer gate for mutation ops.

**Client verification**

- Decode expected token from step 3.1.
- Compute `expected_mac = HMAC-SHA256(token, nonce)` locally.
- Compare `expected_mac` to response `mac` with **`constant_time_eq`** (`core/mcp/src/lib.rs:603–612`) — reuse or expose from `agent_teams_core`.
- **Mismatch or non-200 ⇒ abort.** Do **not** retry with Bearer. Do **not** fall back to “send Bearer anyway.”

**Security properties**

- Squatter without token cannot forge MAC.
- Squatter with wrong token produces wrong MAC.
- Bearer never sent on challenge request — only Host, Origin, public nonce.
- Same-user token theft (T5) remains in scope; challenge does not worsen it.

### 3.3 Mutation request (Bearer allowed)

Only after §3.2 succeeds:

- Same Host / Origin as challenge.
- `Authorization: Bearer <token>` — token from 0600 file, no trimming (`bearer_token_matches` semantics).
- Body: existing `SocketRequest` JSON (same as UDS line protocol).
- Timeouts: reuse `op_timeout(req)` (`core/mcp/src/lib.rs:328–333`, `socket.rs:44`).

### 3.4 Failure modes (fail closed)

| Condition | Sidecar action | Never |
|-----------|----------------|-------|
| Challenge MAC wrong | Abort; surface transport error | Send Bearer |
| Connection refused / timeout | `APP_NOT_RUNNING` | Send Bearer |
| Host/Origin 403 on challenge | Abort | Send Bearer |
| Stale port signals (§4) | Abort | Send Bearer |
| `http_enabled` false | Use UDS only or refuse | HTTP dial |

---

## 4. Stale-port-caveat detection

The port file is a **hint**, not proof of liveness (06-04 concern). The dial MUST implement **at least** the following checks (all local; no secret on wire):

| Check | Rationale | Implementation hint |
|-------|-----------|---------------------|
| **S1 — Port file present iff HTTP expected** | Missing file + `http_enabled` ⇒ listener never bound or disabled | Fail if `http_enabled && !port_file.exists()` |
| **S2 — Live registry present** | App writes `agent-teams-live.json` while running | `read_registry` None ⇒ app-down, skip HTTP mutation dial |
| **S3 — mtime ordering** | Port file written at bind **after** token ensure (`spawn_http_listener:2687–2724`) | Require `mtime(port_file) >= mtime(token_file)` (allow small skew ≤ 2s) |
| **S4 — Registry freshness** | Stale port + dead app: registry absent or older than port file by large delta | If `mtime(registry) < mtime(port_file) - Δ` with Δ ≥ 30s ⇒ treat port as stale |
| **S5 — Challenge success** | Strongest signal | §3.2 MAC verify — **mandatory** regardless of S1–S4 |
| **S6 — Config disabled cleanup** | App removes port file when HTTP off (`2678–2684`) | If `!http_enabled`, port file should be absent; if present, ignore port file |

**Operator-visible stale scenario:** App crash leaves port file pointing at reused port → S4 may warn, **S5 MUST fail** if squatter lacks token.

**Optional hardening (post-MVP):** Port file content `{"port":P,"pid":...,"boot_id":...}` written atomically; sidecar matches live `mcp_http_status` port from AppState via second UDS/Tauri invoke — not available to sidecar today.

---

## 5. Gates the HTTP dial reuses (must not drift)

Import from `agent_teams_core` — **same functions the app uses** (`serve_http_request:2620–2635`).

### 5.1 Headers the sidecar MUST send

| Header | Value | Validator |
|--------|-------|-----------|
| `Host` | `127.0.0.1:<bound_port>` exact | `http_host_allowed` — **not** `localhost` (`core/mcp/src/lib.rs:517–521`, test `990`) |
| `Origin` | `http://127.0.0.1:<bound_port>` (or `http://127.0.0.1`) | `http_origin_allowed` (`534–565`) |
| `Authorization` | `Bearer <token>` | Only after §3.2; `bearer_token_matches` on server |

Non-browser sidecar may omit Origin on server today (`None` ⇒ allowed, `535–536`), but **dial SHOULD send Origin anyway** for consistent rebinding defense and test parity.

### 5.2 Constant-time compares

- Server: `bearer_token_matches` → `constant_time_eq` (`581–596`, `603–612`).
- Client: MAC compare after challenge MUST use same `constant_time_eq` pattern — no `==` on MAC bytes.

### 5.3 Fail-closed patterns (mirror app)

- Empty expected token ⇒ never authorize (`582–584`).
- Missing Host ⇒ 403 (`519–520`).
- Token read error on server ⇒ 401, not bypass (`2630–2632`).
- Malformed port/token files ⇒ abort dial, no network secret.
- `allow_mutations` false ⇒ refuse before dial (sidecar + app `handle_socket_request`).

### 5.4 Double gate on mutations

Even with valid Bearer, `handle_socket_request` re-checks `allow_mutations` (app authoritative). HTTP is a second transport into the **same** handler — no new write path (06-04 AC-1).

---

## 6. Go / no-go recommendation

### Verdict: **NO-GO** for sidecar HTTP dial merge until:

1. **Identity challenge** (§3.2) implemented **app-side and sidecar-side** with tests.
2. **Verify-before-send** integration tests: squatter mock server on stale port MUST NOT receive Bearer (test harness captures headers).
3. **Stale-port** tests for S1–S5 behaviors (at least S5 + S2 + missing port file).
4. **Three-lens security review** (§7) signed off — same discipline as 06-04.

### GO when:

- All §7 checklist items PASS.
- No HIGH/CRITICAL findings; LOW residuals documented like 06-04.
- Sidecar prefers UDS when socket available (no regression to existing `dial_op`).
- Core validator tests remain green (`core/mcp` 21+ tests including `980–1062`).

**Rationale:** Shipping Bearer-first HTTP dial violates the explicit 06-04 deferral and recreates T1/T6 with no compensating control. The listener security is reviewed; **the client proof is missing**.

---

## 7. Security-review checklist (pre-merge)

Mirror 06-04’s **three independent lenses**. Each reviewer records PASS/FAIL + file:line evidence. **Any FAIL on items marked (BLOCKER) stops merge.**

### Lens A — Origin / Host / bind / rebinding (BLOCKER)

- [ ] Sidecar sends `Host: 127.0.0.1:<port>` exact — matches `http_host_allowed` (`core/mcp/src/lib.rs:517–521`).
- [ ] Sidecar sends loopback `Origin`; forged origins rejected on server (tests `1012–1017`).
- [ ] Dial connects to `127.0.0.1` only — never `0.0.0.0`, never hostname resolution for `localhost`.
- [ ] Challenge request respects same Host/Origin as mutation request.
- [ ] No `starts_with` Origin bypass on either side.

### Lens B — Bearer / at-rest / verify-before-send (BLOCKER)

- [ ] Sidecar reads token only from `http_token_path` sibling; verifies 0600 before use (`ensure_http_token:2556–2560` parity).
- [ ] **Bearer not sent** on identity challenge request (capture in test).
- [ ] HMAC challenge uses token as key; MAC compared with `constant_time_eq` (`603–612`).
- [ ] Empty token file ⇒ dial refuses (matches `582–584`).
- [ ] Token never logged, never in error strings (app: `2550`, `2629`; sidecar must match).
- [ ] Regenerate token invalidates old dialers (operator expectation from `mcp_http_regenerate_token:666–671`).

### Lens C — Fail-closed / stale-port / transport (BLOCKER)

- [ ] Stale port file + wrong listener ⇒ challenge fails ⇒ **no Bearer** (T1/T2 test case).
- [ ] `http_enabled: false` ⇒ no HTTP dial (`spawn_http_listener:2677`, sidecar respects config).
- [ ] `allow_mutations: false` ⇒ refuse without dial (`main.rs:289`, app handler).
- [ ] App-down (no live registry) ⇒ `APP_NOT_RUNNING`, no Bearer (`resolve_live:482–484`).
- [ ] UDS path still works unchanged (`socket.rs:43–90`); HTTP is additive fallback.
- [ ] Body size cap respected (64 KiB server; challenge body tiny).
- [ ] Gate order on server unchanged for mutations: POST → Host → Origin → Bearer → body (`2595–2647`).

### Lens D — Implementation completeness (non-lens, BLOCKER)

- [ ] `identity_challenge` handler merged in `serve_http_request` **before** Bearer gate.
- [ ] Sidecar `dial_http_op` (or transport selector) documented in `phase_b/socket.rs`.
- [ ] Unit + integration tests added; `cargo test` green for `core/mcp`, `app`, `agent-teams-mcp`.
- [ ] This document updated with final line refs if handlers move.

---

## 8. Reference map (quick audit)

| Concern | File:line |
|---------|-----------|
| Deferred dial + stale-port caveat | `.paul/phases/06-mcp-context-router/06-04-SUMMARY.md:79–88` |
| Token/port filenames + paths | `core/mcp/src/lib.rs:241–277` |
| `http_host_allowed` | `core/mcp/src/lib.rs:517–521` |
| `http_origin_allowed` | `core/mcp/src/lib.rs:534–565` |
| `bearer_token_matches` + CT compare | `core/mcp/src/lib.rs:581–612` |
| `McpConfig` gates | `core/mcp/src/lib.rs:458–496` |
| HTTP gate order | `app/src-tauri/src/lib.rs:2595–2666` |
| Token 0600 write | `app/src-tauri/src/lib.rs:2499–2519` |
| `spawn_http_listener` + port publish | `app/src-tauri/src/lib.rs:2675–2736` |
| Stale port file removal (HTTP off) | `app/src-tauri/src/lib.rs:2678–2684` |
| UDS peer euid (contrast) | `app/src-tauri/src/lib.rs:2054–2125`, `2378–2407` |
| Sidecar UDS dial | `agent-teams-mcp/src/phase_b/socket.rs:43–90` |
| Sidecar config + mutation gate | `agent-teams-mcp/src/main.rs:165–170`, `289` |
| Validator tests | `core/mcp/src/lib.rs:980–1062` |

---

*Analysis complete — gates Phase-B sidecar HTTP dial implementation. Reviewers: run §7 checklist; merge only on GO (§6).*
