// loop-core.js — tier-2 scalability primitives for agent-teams poll/wait loops.
// PURE scheduling decisions + a small side-effecting PollLoop driver (setTimeout only).
// Vitest-covered like poll-core / rail-core. main.js + engine.js consume this module
// so every loop shares the same limits, backpressure, wake-on-event, and metrics.

/** Max concurrent handler invocations per loop (in-flight latch). */
export const DEFAULT_MAX_IN_FLIGHT = 1;

/** Max parallel sub-tasks a single tick may start (connection / thread budget). */
export const DEFAULT_MAX_CONCURRENT = 64;

/** Default cadences — callers may override; output tick stays aligned with poll-core. */
export const QUEUE_POLL_MS = 1000;
export const BRIDGE_POLL_MS = 2500;

/**
 * Backpressure: skip scheduling another tick while in-flight work exceeds the cap.
 * Strictly-greater-than semantics match poll-core's MAX_PENDING_WRITES gate.
 */
export function shouldSkipTick({ inFlight = 0, maxInFlight = DEFAULT_MAX_IN_FLIGHT } = {}) {
  return inFlight >= maxInFlight;
}

/** Clamp a requested concurrency to [1, maxConcurrent]. */
export function clampConcurrent(requested, maxConcurrent = DEFAULT_MAX_CONCURRENT) {
  const n = Number(requested);
  if (!Number.isFinite(n) || n < 1) return 1;
  return Math.min(Math.floor(n), maxConcurrent);
}

/** Create a fresh metrics snapshot for one named loop. */
export function createLoopMetrics(name = "loop") {
  return {
    name,
    ticks: 0,
    skips: 0,
    errors: 0,
    wakes: 0,
    lastDurationMs: 0,
    inFlight: 0,
    lastTickAt: 0,
  };
}

/** Record one completed handler invocation (mutates metrics). */
export function recordTick(metrics, durationMs) {
  metrics.ticks += 1;
  metrics.lastDurationMs = durationMs;
  metrics.lastTickAt = Date.now();
}

export function recordSkip(metrics) {
  metrics.skips += 1;
}

export function recordError(metrics) {
  metrics.errors += 1;
}

export function recordWake(metrics) {
  metrics.wakes += 1;
}

/** Immutable metrics snapshot for tracing / debug hooks. */
export function metricsSnapshot(metrics) {
  return { ...metrics };
}

/**
 * Event-driven wait with polling fallback (replaces bare while(true)+sleep).
 * `predicate` is polled immediately and after each wake/interval; resolves when
 * true or when `deadlineMs` elapses (returns { settled, timedOut, elapsedMs }).
 */
export async function waitUntil({
  predicate,
  deadlineMs,
  tickMs = 400,
  onTick,
  subscribe,
  now = () => Date.now(),
  sleep = (ms) => new Promise((r) => setTimeout(r, ms)),
} = {}) {
  const start = now();
  const deadline = start + (deadlineMs || 0);
  let settled = false;
  let unsub = () => {};

  const check = async () => {
    settled = !!(await predicate());
    if (typeof onTick === "function") {
      onTick({ settled, elapsedMs: now() - start, inFlight: false });
    }
    return settled;
  };

  if (typeof subscribe === "function") {
    unsub = subscribe(() => { check().catch(() => {}); });
  }

  if (await check()) {
    unsub();
    return { settled: true, timedOut: false, elapsedMs: now() - start };
  }

  while (now() < deadline) {
    await sleep(tickMs);
    if (await check()) {
      unsub();
      return { settled: true, timedOut: false, elapsedMs: now() - start };
    }
  }

  unsub();
  return { settled: false, timedOut: true, elapsedMs: now() - start };
}

/**
 * Side-effecting poll loop: one timer chain, in-flight backpressure, optional
 * trace hook, and wake() for event-driven acceleration between ticks.
 */
export function createPollLoop({
  name = "poll",
  intervalMs,
  handler,
  maxInFlight = DEFAULT_MAX_IN_FLIGHT,
  enabled = () => true,
  onTrace,
  now = () => Date.now(),
  schedule = (fn, ms) => setTimeout(fn, ms),
} = {}) {
  if (typeof handler !== "function") {
    throw new TypeError("createPollLoop: handler must be a function");
  }
  const ms = Number(intervalMs);
  if (!Number.isFinite(ms) || ms < 1) {
    throw new TypeError("createPollLoop: intervalMs must be a positive number");
  }

  const metrics = createLoopMetrics(name);
  let timer = null;
  let disposed = false;
  let wakePending = false;

  const trace = (event, extra) => {
    if (typeof onTrace === "function") {
      try { onTrace(event, { ...metricsSnapshot(metrics), ...extra }); } catch (_) {}
    }
  };

  const tick = () => {
    if (disposed) return;
    timer = null;
    // Chain the next tick before handler work — legacy poll*() always rescheduled at the end.
    scheduleNext();

    if (shouldSkipTick({ inFlight: metrics.inFlight, maxInFlight })) {
      recordSkip(metrics);
      trace("skip", { reason: "backpressure" });
      return;
    }

    if (!enabled()) {
      trace("skip", { reason: "disabled" });
      return;
    }

    metrics.inFlight += 1;
    const t0 = now();
    trace("start", {});
    Promise.resolve()
      .then(() => handler({ metrics: metricsSnapshot(metrics), wake: () => wake() }))
      .then(() => {
        recordTick(metrics, now() - t0);
        trace("done", {});
      })
      .catch(() => {
        recordError(metrics);
        trace("error", {});
      })
      .finally(() => {
        metrics.inFlight = Math.max(0, metrics.inFlight - 1);
      });
  };

  const scheduleNext = () => {
    if (disposed) return;
    const delay = wakePending ? 0 : ms;
    wakePending = false;
    timer = schedule(tick, delay);
  };

  const wake = () => {
    if (disposed) return;
    recordWake(metrics);
    trace("wake", {});
    wakePending = true;
    if (timer != null) {
      clearTimeout(timer);
      timer = null;
    }
    scheduleNext();
  };

  return {
    name,
    metrics,
    start() {
      if (disposed || timer != null) return;
      wakePending = true; // first tick runs immediately (legacy poll*() semantics)
      scheduleNext();
    },
    stop() {
      if (timer != null) {
        clearTimeout(timer);
        timer = null;
      }
    },
    wake,
    dispose() {
      disposed = true;
      if (timer != null) {
        clearTimeout(timer);
        timer = null;
      }
    },
    snapshot: () => metricsSnapshot(metrics),
  };
}
