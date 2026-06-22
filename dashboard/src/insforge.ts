// InsForge SDK client for the agent-teams run-history dashboard.
//
// SHAPE VERIFIED against `@insforge/sdk` TypeScript docs (db-sdk + real-time):
//   - createClient({ baseUrl, anonKey })
//   - insforge.database.from(table).select().eq().order().limit() -> { data, error }
//   - insforge.realtime.connect() / .subscribe(channel) / .on(event, cb) / .off / .unsubscribe
// If `dashboard/db/INSFORGE-SETUP.md` (written by Agent-1) documents a different
// client construction or channel convention, reconcile against that file — it is
// the authoritative source for THIS instance's URL / anon key / channel pattern.
//
// Connection details come from Vite env vars (typed in vite-env.d.ts, set in a
// .env file or the host's build env):
//   VITE_INSFORGE_URL       — e.g. https://insforge-sandbox.up.railway.app
//   VITE_INSFORGE_ANON_KEY  — anon JWT (get-anon-key); never expires, read posture.

import { createClient } from "@insforge/sdk";

const baseUrl = import.meta.env.VITE_INSFORGE_URL ?? "";
const anonKey = import.meta.env.VITE_INSFORGE_ANON_KEY ?? "";

if (!baseUrl) {
  // Non-fatal: createClient may still construct, but queries will fail. Surface it
  // loudly in dev so a missing .env is obvious rather than a silent empty table.
  console.warn(
    "[insforge] VITE_INSFORGE_URL is empty — set it in .env (see db/INSFORGE-SETUP.md).",
  );
}

export const insforge = createClient({
  baseUrl,
  anonKey,
});
