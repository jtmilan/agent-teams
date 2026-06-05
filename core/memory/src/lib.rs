//! Agent Teams — BridgeMemory note store (Mem-1, Phase 10 / D49).
//!
//! A zero-dep (serde + std) note store targeting **pain #3 (context loss)**: the
//! operator loses the thread of *why* a thing was decided across panes, restarts,
//! and the `state_root` startup wipe.
//!
//! ## Why this diverges from `core/task`
//! `core/task` stores ALL records in ONE shared JSONL with a read-modify-write
//! `upsert` — a lost-update race (two writers each read the old set; the later
//! rewrite clobbers the earlier note). Acceptable for a single-app-session,
//! human-paced kanban; NOT acceptable for an MCP store an external agent may write
//! concurrently. So this store is a **DIRECTORY of per-note files** with
//! **atomic-rename + last-writer-wins** (PRD §15.4, "specify before coding — no
//! upstream conflict model to copy"). We MIRROR `core/task`'s path-helper mechanic
//! (takes `state_root` as an arg, never reads `$HOME` → hermetic tests) and its
//! tolerant-reader/serde shape, and DELIBERATELY DIVERGE its layout.
//!
//! ## Topology (out-of-tree, App-Support sibling, repo-keyed)
//! ```text
//! <state_root>/..                         (the parent the sibling idiom targets)
//!  └─ <name>-memory/                       (the memory ROOT — survives the D7 wipe)
//!      └─ <repo-key>/                      (one subdir per repo)
//!          ├─ <note-id>.json               (ONE file per note — the concurrency unit)
//!          └─ .<note-id>.json.tmp.<pid>.<n> (transient write temp, renamed over the target)
//! ```
//! The dir is a SIBLING of `state_root` (the only placement that survives the D7
//! startup wipe) and stays SEPARATE from any `bridge/<run-id>/` fold directory.
//!
//! ## Concurrency (net-new; no upstream model)
//! - WRITE = `serde_json::to_vec_pretty` → temp file → `fs::rename` over the target.
//!   `rename` is atomic on the same filesystem, so a reader sees the whole old file
//!   or the whole new file — never a partial.
//! - Distinct notes never contend (separate files).
//! - Same note = **last-writer-wins** by rename; NO lock, NO merge, NO CRDT.
//!   `updated_at` is the informational newer-marker; the rename is the arbiter.
//!
//! Model A holds trivially: the store touches no PTY, sets no agent state, never
//! enters `rank()`. It is a notes file, not an approval surface (the `runs.jsonl`
//! posture). The 4 MCP tools that wrap it are **ungated** (pure file I/O).

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A durable note. This is the shape Phase 11's memory graph consumes — pin it.
///
/// `id` is **server-minted** (a deliberate divergence from `core/task`, which takes
/// caller-supplied ids). `links` key **by note-id** (rename-safe: a retitled note
/// keeps its edges); backlinks are DERIVED (scanned), never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Note {
    /// Server-minted, e.g. `mem_<unix_ms>_<pid>_<counter>`.
    pub id: String,
    pub title: String,
    /// Note text (markdown by convention; opaque to the store).
    pub body: String,
    /// Free-form labels; drives `suggest` (shared-tag heuristic).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Outbound edges, BY NOTE-ID. Phase 11 reads these.
    #[serde(default)]
    pub links: Vec<String>,
    /// unix ms.
    pub created_at: u64,
    /// unix ms; bumped on every write. The LWW newer-marker.
    pub updated_at: u64,
}

/// A partial update for [`update_note`]. `None` fields are left unchanged.
#[derive(Debug, Clone, Default)]
pub struct NotePatch {
    pub title: Option<String>,
    pub body: Option<String>,
    pub tags: Option<Vec<String>>,
    pub links: Option<Vec<String>>,
}

/// A `suggest_connections` candidate + why it scored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Suggestion {
    pub note: Note,
    pub score: u32,
    /// Human-readable reasons (shared tags / shared link targets / shared terms).
    pub reasons: Vec<String>,
}

static WRITE_NONCE: AtomicU64 = AtomicU64::new(0);
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Server-minted note id. Unique within a process (atomic counter) and across
/// processes (pid + millis). Zero-dep (no uuid/ulid/rand crate).
fn mint_id() -> String {
    let c = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("mem_{}_{}_{}", now_ms(), std::process::id(), c)
}

/// FNV-1a — a stable (version-independent) zero-dep hash, used to repo-key the
/// store. `DefaultHasher` is NOT stable across compiler versions, so we hand-roll
/// FNV-1a to keep a repo's notes at a stable path forever.
fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The memory ROOT — a SIBLING of `state_root` (`<state_root>/../<name>-memory`),
/// mirroring `tasks_path`/`registry_path`. `None` when `state_root` has no parent.
/// Takes `state_root` as an ARG (never reads `$HOME`) so tests stay hermetic.
pub fn memory_root(state_root: &Path) -> Option<PathBuf> {
    let name = state_root
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "agent-teams".to_string());
    state_root.parent().map(|p| p.join(format!("{name}-memory")))
}

/// A stable repo-key from a repo path (FNV-1a of the canonicalized path). The
/// sidecar uses this to give each project its own notes subdir; tests pass a key
/// directly to [`repo_dir`].
pub fn repo_key_for(repo_path: &Path) -> String {
    let canon = repo_path
        .canonicalize()
        .unwrap_or_else(|_| repo_path.to_path_buf());
    format!("repo_{:016x}", fnv1a(&canon.to_string_lossy()))
}

/// `<root>/<sanitized repo-key>` — the per-repo notes dir. Created on first write.
pub fn repo_dir(root: &Path, repo_key: &str) -> PathBuf {
    root.join(sanitize_key(repo_key))
}

/// Keep a repo-key a single safe path component (no `/`, no `..`).
fn sanitize_key(key: &str) -> String {
    let s: String = key
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() {
        "default".to_string()
    } else {
        s
    }
}

fn note_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn ser_err(e: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Atomic write: serialize → temp file in the SAME dir → `fs::rename` over the
/// target. A reader never sees a partial; an interrupted write leaves the prior
/// note intact and the temp (which the reader skips) behind.
fn write_note_atomic(dir: &Path, note: &Note) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let data = serde_json::to_vec_pretty(note).map_err(ser_err)?;
    let nonce = WRITE_NONCE.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{}.json.tmp.{}.{}", note.id, std::process::id(), nonce));
    std::fs::write(&tmp, &data)?;
    // Atomic same-filesystem replace. On error, clean up the temp.
    if let Err(e) = std::fs::rename(&tmp, note_path(dir, &note.id)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Create + atomically store a new note (server-minted id + timestamps).
pub fn create_note(
    dir: &Path,
    title: String,
    body: String,
    tags: Vec<String>,
    links: Vec<String>,
) -> io::Result<Note> {
    let now = now_ms();
    let note = Note {
        id: mint_id(),
        title,
        body,
        tags,
        links,
        created_at: now,
        updated_at: now,
    };
    write_note_atomic(dir, &note)?;
    Ok(note)
}

/// Read one note by id; `None` if absent or unparseable (tolerant).
pub fn get_note(dir: &Path, id: &str) -> Option<Note> {
    let data = std::fs::read(note_path(dir, id)).ok()?;
    serde_json::from_slice(&data).ok()
}

/// All notes in `dir`, tolerant: skips temps (`.`-prefixed), non-`.json`, and
/// unparseable files. Sorted by `created_at` then `id` for determinism.
pub fn list_notes(dir: &Path) -> Vec<Note> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        if let Ok(data) = std::fs::read(entry.path()) {
            if let Ok(note) = serde_json::from_slice::<Note>(&data) {
                out.push(note);
            }
        }
    }
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Apply a patch (LWW atomic write); `Ok(None)` if the id does not exist.
pub fn update_note(dir: &Path, id: &str, patch: NotePatch) -> io::Result<Option<Note>> {
    let Some(mut note) = get_note(dir, id) else {
        return Ok(None);
    };
    if let Some(t) = patch.title {
        note.title = t;
    }
    if let Some(b) = patch.body {
        note.body = b;
    }
    if let Some(tg) = patch.tags {
        note.tags = tg;
    }
    if let Some(l) = patch.links {
        note.links = l;
    }
    note.updated_at = now_ms();
    write_note_atomic(dir, &note)?;
    Ok(Some(note))
}

/// Atomically delete a note; `Ok(false)` if it did not exist.
pub fn delete_note(dir: &Path, id: &str) -> io::Result<bool> {
    match std::fs::remove_file(note_path(dir, id)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Tokenize for search/suggest: split on non-alphanumerics, lowercase, drop
/// 1-char tokens. Zero-dep, deterministic.
fn tokenize(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(|t| t.to_lowercase())
        .collect()
}

/// Case-insensitive token search over title + body + tags; ranked by match count,
/// capped by `limit`. Zero-dep (no index, no embeddings).
pub fn search_notes(notes: &[Note], query: &str, limit: usize) -> Vec<Note> {
    let q: HashSet<String> = tokenize(query).into_iter().collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(u32, &Note)> = notes
        .iter()
        .filter_map(|n| {
            let hay: HashSet<String> =
                tokenize(&format!("{} {} {}", n.title, n.body, n.tags.join(" ")))
                    .into_iter()
                    .collect();
            let score = q.iter().filter(|t| hay.contains(*t)).count() as u32;
            (score > 0).then_some((score, n))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.created_at.cmp(&b.1.created_at)));
    scored.into_iter().take(limit).map(|(_, n)| n.clone()).collect()
}

/// DERIVED backlinks: notes whose `links` contain `target_id`. Never stored on the
/// target (no write-amplification, no second source of truth).
pub fn backlinks(notes: &[Note], target_id: &str) -> Vec<Note> {
    notes
        .iter()
        .filter(|n| n.links.iter().any(|l| l == target_id))
        .cloned()
        .collect()
}

/// Zero-dep relatedness for `target_id`: shared tags (×3) + shared link-targets
/// (×2) + title/body token overlap (×1). NO embeddings. Ranked, capped by `limit`.
pub fn suggest(notes: &[Note], target_id: &str, limit: usize) -> Vec<Suggestion> {
    let Some(target) = notes.iter().find(|n| n.id == target_id) else {
        return Vec::new();
    };
    let t_tags: HashSet<&String> = target.tags.iter().collect();
    let t_links: HashSet<&String> = target.links.iter().collect();
    let t_tokens: HashSet<String> = tokenize(&format!("{} {}", target.title, target.body))
        .into_iter()
        .collect();

    let mut out: Vec<Suggestion> = notes
        .iter()
        .filter(|n| n.id != target_id)
        .filter_map(|n| {
            let mut score = 0u32;
            let mut reasons = Vec::new();

            let shared_tags = n.tags.iter().filter(|t| t_tags.contains(t)).count();
            if shared_tags > 0 {
                score += 3 * shared_tags as u32;
                reasons.push(format!("{shared_tags} shared tag(s)"));
            }
            let shared_links = n.links.iter().filter(|l| t_links.contains(l)).count();
            if shared_links > 0 {
                score += 2 * shared_links as u32;
                reasons.push(format!("{shared_links} shared link target(s)"));
            }
            let n_tokens: HashSet<String> = tokenize(&format!("{} {}", n.title, n.body))
                .into_iter()
                .collect();
            let overlap = n_tokens.intersection(&t_tokens).count();
            if overlap > 0 {
                score += overlap as u32;
                reasons.push(format!("{overlap} shared term(s)"));
            }
            (score > 0).then(|| Suggestion {
                note: n.clone(),
                score,
                reasons,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.note.created_at.cmp(&b.note.created_at)));
    out.truncate(limit);
    out
}

// ───────────── Phase 11 / Mem-2: the memory graph PROJECTION (D50) ──────────────
//
// `build_graph` is a PURE projection over the notes — it owns NO durable file and
// re-implements NO note I/O (single-source, like `compute_queue` over events.jsonl).
// Edges: hard `"link"` edges from each note's outbound `links[]` (the author-made
// edges; reconciled from the 11-01 plan's inferred `backlinks[]` — this store uses
// outbound `links`), plus soft `"suggested"` edges from `suggest`. A suggested edge
// that duplicates a hard edge (either direction) is dropped — the hard edge wins.

/// One graph node = one note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    /// Edge count touching this node (size/sort hint for the view).
    pub degree: u32,
    pub updated_at: u64,
}

/// One graph edge. `kind` is `"link"` (hard, author-made, directed) or
/// `"suggested"` (soft, heuristic, rendered undirected).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
}

/// Object-rooted projection (MCP `outputSchema` requires a root object).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MemoryGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Number of soft suggestions to consider per note when building edges (kept small
/// so the graph stays sparse — this is a minimal node-link view, NOT a dense
/// force-graph).
const SUGGEST_EDGES_PER_NODE: usize = 3;

/// Build the memory graph PROJECTION from a note set. Pure; owns no durable file.
pub fn build_graph(notes: &[Note]) -> MemoryGraph {
    let ids: HashSet<&str> = notes.iter().map(|n| n.id.as_str()).collect();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut hard_seen: HashSet<(String, String)> = HashSet::new();

    // Hard "link" edges from outbound links[]; drop self-loops + dangling targets; de-dup.
    for n in notes {
        for l in &n.links {
            if l == &n.id || !ids.contains(l.as_str()) {
                continue;
            }
            if hard_seen.insert((n.id.clone(), l.clone())) {
                edges.push(GraphEdge {
                    from: n.id.clone(),
                    to: l.clone(),
                    kind: "link".to_string(),
                });
            }
        }
    }

    // Soft "suggested" edges; undirected-canonical de-dup; suppressed where a hard
    // edge already connects the pair (either direction).
    let mut sug_seen: HashSet<(String, String)> = HashSet::new();
    for n in notes {
        for s in suggest(notes, &n.id, SUGGEST_EDGES_PER_NODE) {
            let (a, b) = (n.id.clone(), s.note.id);
            if a == b {
                continue;
            }
            if hard_seen.contains(&(a.clone(), b.clone()))
                || hard_seen.contains(&(b.clone(), a.clone()))
            {
                continue;
            }
            let canon = if a < b { (a, b) } else { (b, a) };
            if sug_seen.insert(canon.clone()) {
                edges.push(GraphEdge {
                    from: canon.0,
                    to: canon.1,
                    kind: "suggested".to_string(),
                });
            }
        }
    }

    let mut degree: HashMap<&str, u32> = HashMap::new();
    for e in &edges {
        *degree.entry(e.from.as_str()).or_insert(0) += 1;
        *degree.entry(e.to.as_str()).or_insert(0) += 1;
    }
    let nodes = notes
        .iter()
        .map(|n| GraphNode {
            id: n.id.clone(),
            title: n.title.clone(),
            degree: *degree.get(n.id.as_str()).unwrap_or(&0),
            updated_at: n.updated_at,
        })
        .collect();

    MemoryGraph { nodes, edges }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermetic tempdir; `state_root` is NESTED under `root` so the memory sibling
    /// lands OUTSIDE the wiped dir (mirrors core/task's `survives_state_root_wipe`).
    struct Scratch {
        root: PathBuf,
    }
    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "at-mem-test-{}-{}-{}",
                std::process::id(),
                tag,
                WRITE_NONCE.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Scratch { root }
        }
        fn state_root(&self) -> PathBuf {
            self.root.join("state")
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn dir_for(s: &Scratch) -> (PathBuf, PathBuf) {
        let sr = s.state_root();
        std::fs::create_dir_all(&sr).unwrap();
        let root = memory_root(&sr).unwrap();
        (sr, repo_dir(&root, "repo_test"))
    }

    #[test]
    fn round_trip_create_get() {
        let s = Scratch::new("rt");
        let (_sr, dir) = dir_for(&s);
        let n = create_note(
            &dir,
            "Why Tauri".into(),
            "Rust core + web UI.".into(),
            vec!["arch".into()],
            vec![],
        )
        .unwrap();
        let got = get_note(&dir, &n.id).unwrap();
        assert_eq!(got, n);
        assert!(n.id.starts_with("mem_"));
    }

    #[test]
    fn survives_state_root_wipe() {
        let s = Scratch::new("wipe");
        let (sr, dir) = dir_for(&s);
        let n = create_note(&dir, "t".into(), "b".into(), vec![], vec![]).unwrap();
        // The D7 startup wipe nukes state_root...
        std::fs::remove_dir_all(&sr).unwrap();
        // ...but the memory sibling and the note survive.
        assert!(sr.parent().unwrap().join("state-memory").exists());
        assert_eq!(get_note(&dir, &n.id).unwrap(), n);
    }

    #[test]
    fn per_note_files_no_shared_jsonl() {
        let s = Scratch::new("pernote");
        let (_sr, dir) = dir_for(&s);
        let a = create_note(&dir, "a".into(), "x".into(), vec![], vec![]).unwrap();
        let b = create_note(&dir, "b".into(), "y".into(), vec![], vec![]).unwrap();
        // Each note is its own file; no single JSONL holds both.
        assert!(dir.join(format!("{}.json", a.id)).is_file());
        assert!(dir.join(format!("{}.json", b.id)).is_file());
        assert_eq!(list_notes(&dir).len(), 2);
        // No `*-memory.jsonl` shared file exists.
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            assert!(!e.file_name().to_string_lossy().ends_with("memory.jsonl"));
        }
    }

    #[test]
    fn interrupted_write_temp_is_skipped_prior_intact() {
        let s = Scratch::new("interrupt");
        let (_sr, dir) = dir_for(&s);
        let n = create_note(&dir, "good".into(), "body".into(), vec![], vec![]).unwrap();
        // Simulate an interrupted write: a temp file present, rename never done.
        std::fs::write(
            dir.join(format!(".{}.json.tmp.{}.999", n.id, std::process::id())),
            b"{ partial garbage",
        )
        .unwrap();
        // Reader skips the temp; the prior note is intact.
        let all = list_notes(&dir);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0], n);
    }

    #[test]
    fn distinct_notes_both_survive() {
        let s = Scratch::new("distinct");
        let (_sr, dir) = dir_for(&s);
        let a = create_note(&dir, "a".into(), "1".into(), vec![], vec![]).unwrap();
        let b = create_note(&dir, "b".into(), "2".into(), vec![], vec![]).unwrap();
        assert!(get_note(&dir, &a.id).is_some());
        assert!(get_note(&dir, &b.id).is_some());
    }

    #[test]
    fn same_note_last_writer_wins_whole() {
        let s = Scratch::new("lww");
        let (_sr, dir) = dir_for(&s);
        let n = create_note(&dir, "v1".into(), "first".into(), vec![], vec![]).unwrap();
        // Two writers of the SAME id: the later rename wins WHOLESALE (not merged).
        let mut a = n.clone();
        a.body = "writer-A".into();
        let mut b = n.clone();
        b.body = "writer-B".into();
        write_note_atomic(&dir, &a).unwrap();
        write_note_atomic(&dir, &b).unwrap(); // last writer
        let got = get_note(&dir, &n.id).unwrap();
        assert_eq!(got.body, "writer-B");
        assert!(got.body != "writer-A" && !got.body.contains("writer-A"));
        // update_note path bumps updated_at + LWW.
        let upd = update_note(
            &dir,
            &n.id,
            NotePatch {
                title: Some("v2".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(get_note(&dir, &n.id).unwrap().title, "v2");
        assert!(upd.updated_at >= n.created_at);
    }

    #[test]
    fn backlinks_derived_links_by_id_stable_across_retitle() {
        let s = Scratch::new("backlinks");
        let (_sr, dir) = dir_for(&s);
        let b = create_note(&dir, "B".into(), "target".into(), vec![], vec![]).unwrap();
        let a = create_note(&dir, "A".into(), "links to B".into(), vec![], vec![b.id.clone()])
            .unwrap();
        let notes = list_notes(&dir);
        let bl = backlinks(&notes, &b.id);
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].id, a.id);
        // B's stored file must NOT contain a materialized backlink to A.
        let b_raw = std::fs::read_to_string(note_path(&dir, &b.id)).unwrap();
        assert!(!b_raw.contains(&a.id));
        // Retitle B: links-by-id keep A's edge intact (rename-safe).
        update_note(&dir, &b.id, NotePatch { title: Some("B-renamed".into()), ..Default::default() })
            .unwrap();
        let notes2 = list_notes(&dir);
        assert_eq!(backlinks(&notes2, &b.id).len(), 1);
    }

    #[test]
    fn suggest_ranks_zero_dep() {
        let s = Scratch::new("suggest");
        let (_sr, dir) = dir_for(&s);
        let t = create_note(
            &dir,
            "Tauri choice".into(),
            "rust pty supervision".into(),
            vec!["arch".into(), "tauri".into()],
            vec![],
        )
        .unwrap();
        let near = create_note(
            &dir,
            "Rust core".into(),
            "rust pty file watch".into(),
            vec!["arch".into()],
            vec![],
        )
        .unwrap();
        let _far = create_note(&dir, "Lunch".into(), "tacos".into(), vec!["food".into()], vec![])
            .unwrap();
        let notes = list_notes(&dir);
        let sg = suggest(&notes, &t.id, 10);
        assert!(!sg.is_empty());
        // The arch+rust+pty note ranks first; the unrelated note is absent or last.
        assert_eq!(sg[0].note.id, near.id);
        assert!(sg[0].score > 0 && !sg[0].reasons.is_empty());
        assert!(sg.iter().all(|x| x.note.id != t.id)); // never suggest self
    }

    #[test]
    fn build_graph_classifies_links_and_suggested() {
        let s = Scratch::new("graph");
        let (_sr, dir) = dir_for(&s);
        let b = create_note(&dir, "B".into(), "rust pty supervision".into(), vec!["arch".into()], vec![])
            .unwrap();
        // A links to B (hard edge) and shares tag+terms with C (soft edge candidate).
        let a = create_note(
            &dir,
            "A".into(),
            "rust pty file watch".into(),
            vec!["arch".into()],
            vec![b.id.clone()],
        )
        .unwrap();
        let notes = list_notes(&dir);
        let g = build_graph(&notes);
        assert_eq!(g.nodes.len(), 2);
        // Exactly one hard "link" edge A->B.
        let links: Vec<_> = g.edges.iter().filter(|e| e.kind == "link").collect();
        assert_eq!(links.len(), 1);
        assert_eq!((links[0].from.as_str(), links[0].to.as_str()), (a.id.as_str(), b.id.as_str()));
        // The A~B pair is NOT also emitted as a suggested edge (hard edge wins).
        assert!(!g.edges.iter().any(|e| e.kind == "suggested"
            && ((e.from == a.id && e.to == b.id) || (e.from == b.id && e.to == a.id))));
        // Degree reflects the edge.
        assert!(g.nodes.iter().find(|n| n.id == a.id).unwrap().degree >= 1);
    }

    #[test]
    fn build_graph_drops_self_loops_dangling_and_empty() {
        let s = Scratch::new("graph2");
        let (_sr, dir) = dir_for(&s);
        // Self-link + dangling link → no hard edges.
        let only = create_note(&dir, "solo".into(), "x".into(), vec![], vec![]).unwrap();
        update_note(
            &dir,
            &only.id,
            NotePatch {
                links: Some(vec![only.id.clone(), "mem_does_not_exist".into()]),
                ..Default::default()
            },
        )
        .unwrap();
        let g = build_graph(&list_notes(&dir));
        assert_eq!(g.nodes.len(), 1);
        assert!(g.edges.iter().all(|e| e.kind != "link")); // self + dangling dropped
        // Empty store → empty graph.
        let empty = build_graph(&[]);
        assert!(empty.nodes.is_empty() && empty.edges.is_empty());
    }

    // ── Real-thread concurrency hardening (this store is written CONCURRENTLY by
    //    external MCP agents — the earlier tests simulate sequentially). ──

    #[test]
    fn concurrent_distinct_creates_all_survive() {
        use std::sync::Arc;
        let s = Scratch::new("conc-distinct");
        let (_sr, dir) = dir_for(&s);
        let dir = Arc::new(dir);
        let n = 16usize;
        let handles: Vec<_> = (0..n)
            .map(|i| {
                let dir = Arc::clone(&dir);
                std::thread::spawn(move || {
                    create_note(&dir, format!("t{i}"), format!("body {i}"), vec![], vec![])
                        .unwrap()
                        .id
                })
            })
            .collect();
        let ids: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        // Distinct notes never contend → all N present + readable, all ids unique.
        let all = list_notes(&dir);
        assert_eq!(all.len(), n);
        for id in &ids {
            assert!(get_note(&dir, id).is_some());
        }
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), n);
    }

    #[test]
    fn concurrent_same_id_writes_lww_never_corrupt() {
        use std::sync::Arc;
        let s = Scratch::new("conc-same");
        let (_sr, dir) = dir_for(&s);
        let base = create_note(&dir, "base".into(), "v0".into(), vec![], vec![]).unwrap();
        let dir = Arc::new(dir);
        let id = Arc::new(base.id.clone());
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let dir = Arc::clone(&dir);
                let id = Arc::clone(&id);
                std::thread::spawn(move || {
                    let mut note = get_note(&dir, &id).unwrap();
                    note.body = format!("writer-{i}");
                    note.updated_at = now_ms();
                    write_note_atomic(&dir, &note).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        // After concurrent same-id writes: the note is ALWAYS a whole, parseable note
        // (atomic rename → no partial), its body is exactly one writer's (LWW, not merged).
        let got = get_note(&dir, &id).expect("note readable & whole after concurrent writes");
        assert!(got.body.starts_with("writer-") || got.body == "v0");
        // Exactly one `.json` file for the id; no leftover temp files.
        let entries: Vec<_> = std::fs::read_dir(dir.as_path()).unwrap().flatten().collect();
        let jsons = entries
            .iter()
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                !n.starts_with('.') && n.ends_with(".json")
            })
            .count();
        let temps = entries
            .iter()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .count();
        assert_eq!(jsons, 1, "exactly one note file survives");
        assert_eq!(temps, 0, "no temp files left behind");
    }
}
