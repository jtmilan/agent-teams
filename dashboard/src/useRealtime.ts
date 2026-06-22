// Realtime subscription for a single in-flight run.
//
// Per the integration design (§5), an `AFTER UPDATE` trigger on `acp_runs` calls
//   realtime.publish('acp_run:'||NEW.run_id, 'phase',
//                     jsonb_build_object('phase', NEW.phase, 'verdict', NEW.verdict))
// so each phase/verdict change pushes one `'phase'` event on channel
// `acp_run:<runId>`. This module subscribes the dashboard to that channel.
//
// SHAPE VERIFIED against `@insforge/sdk` realtime docs:
//   connect() -> Promise<void>
//   subscribe(channel) -> Promise<{ ok, channel, error? }>
//   on(event, cb) / off(event, cb)        (cb receives payload incl. `meta`)
//   unsubscribe(channel) (fire-and-forget)
// ASSUMPTION the integrator should verify against db/INSFORGE-SETUP.md (Agent-1):
//   (1) channel name is exactly `acp_run:<runId>` (no extra namespace prefix);
//   (2) the published event name is `'phase'`;
//   (3) the payload carries `phase` and `verdict` as top-level string fields
//       (alongside the SDK-injected `meta`).
// If the trigger publishes a different event name or nests the data, adjust
// EVENT_NAME / the payload read below.

import { insforge } from "./insforge.ts";

const EVENT_NAME = "phase";

/**
 * Payload the trigger publishes, plus the SDK's `meta` envelope (ignored here).
 * `meta` is optional/loosely typed so this stays compatible whether or not the
 * SDK constrains `on<T>` to its `SocketMessage` shape — we only read phase/verdict.
 */
interface PhasePayload {
  meta?: unknown;
  phase?: unknown;
  verdict?: unknown;
}

/**
 * Subscribe to a run's live phase/verdict stream.
 *
 * @param runId    the acp_runs.run_id to watch
 * @param onUpdate called on each phase/verdict push with normalized strings
 * @returns an idempotent unsubscribe function (safe to call before setup settles)
 */
export function subscribeRun(
  runId: string,
  onUpdate: (payload: { phase?: string; verdict?: string }) => void,
): () => void {
  const channel = `acp_run:${runId}`;
  let active = true;

  const handler = (payload: PhasePayload): void => {
    const update: { phase?: string; verdict?: string } = {};
    if (typeof payload?.phase === "string") update.phase = payload.phase;
    if (typeof payload?.verdict === "string") update.verdict = payload.verdict;
    // Only fire when there is something to report.
    if (update.phase !== undefined || update.verdict !== undefined) {
      onUpdate(update);
    }
  };

  // connect() + subscribe() are async; subscribeRun's contract is a sync teardown,
  // so we kick off setup and let teardown short-circuit if it runs first.
  void (async () => {
    try {
      await insforge.realtime.connect();
      if (!active) return; // unsubscribed before the socket came up
      const res = await insforge.realtime.subscribe(channel);
      if (!active) {
        // Subscribed late; immediately tear back down.
        insforge.realtime.unsubscribe(channel);
        return;
      }
      if (!res.ok) {
        console.warn(
          `[realtime] subscribe to ${channel} failed:`,
          res.error?.message ?? "unknown error",
        );
        return;
      }
      insforge.realtime.on<PhasePayload>(EVENT_NAME, handler);
    } catch (err) {
      console.warn(
        `[realtime] connect/subscribe error for ${channel}:`,
        err instanceof Error ? err.message : String(err),
      );
    }
  })();

  return () => {
    if (!active) return;
    active = false;
    try {
      insforge.realtime.off(EVENT_NAME, handler);
      insforge.realtime.unsubscribe(channel);
    } catch (err) {
      console.warn(
        `[realtime] unsubscribe error for ${channel}:`,
        err instanceof Error ? err.message : String(err),
      );
    }
  };
}
