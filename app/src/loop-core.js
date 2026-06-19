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
  token = null,
  registry = null,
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

  // Cancellation: a passed-in token (or disposal) is a hard stop for every code path.
  const isDead = () => disposed || (token?.isCancelled ?? false);

  const trace = (event, extra) => {
    if (typeof onTrace === "function") {
      try { onTrace(event, { ...metricsSnapshot(metrics), ...extra }); } catch (_) {}
    }
  };

  const tick = () => {
    if (isDead()) return;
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
    if (isDead()) return;
    const delay = wakePending ? 0 : ms;
    wakePending = false;
    timer = schedule(tick, delay);
  };

  const wake = () => {
    if (isDead()) return;
    recordWake(metrics);
    trace("wake", {});
    wakePending = true;
    if (timer != null) {
      clearTimeout(timer);
      timer = null;
    }
    scheduleNext();
  };

  const api = {
    name,
    metrics,
    start() {
      if (isDead() || timer != null) return;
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

  // Cancellation wiring (both optional, both idempotent via the `disposed` flag):
  // token.cancel() tears the timer down; registry.shutdown() does too (belt + braces).
  if (token) token.onCancel(() => api.dispose());
  if (registry) registry.register(() => api.dispose());

  return api;
}

// ── Structured cancellation primitives (grafted from p16) ─────────────────────
// Self-contained, zero-dep, vitest-proven. createPollLoop above is now
// cancellation-aware via these; createScheduledLoop stays exported as a tested
// public primitive (timers/cron paths may use it) though the 3 main.js poll
// loops keep createPollLoop (they need the in-flight latch, wake, and metrics).

/** Structured cancellation — parent cancel cascades to children. */
export class CancellationToken {
  constructor(parent = null) {
    this._cancelled = false;
    this._parent = parent;
    this._children = new Set();
    this._onCancel = new Set();
    if (parent) parent._children.add(this);
  }

  get isCancelled() {
    return this._cancelled || (this._parent?.isCancelled ?? false);
  }

  cancel() {
    if (this._cancelled) return;
    this._cancelled = true;
    for (const child of [...this._children]) child.cancel();
    for (const fn of [...this._onCancel]) {
      try { fn(); } catch (_) { /* teardown must not throw */ }
    }
    this._onCancel.clear();
  }

  /** Child token cancelled when this token (or an ancestor) is cancelled. */
  child() {
    return new CancellationToken(this);
  }

  /** Register a one-shot callback fired on cancel (also fires immediately if already cancelled). */
  onCancel(fn) {
    if (this.isCancelled) {
      try { fn(); } catch (_) {}
      return () => {};
    }
    this._onCancel.add(fn);
    return () => { this._onCancel.delete(fn); };
  }
}

/** RAII guard — runs the cleanup fn on dispose / when the guard is dropped. */
export class ScopedCleanup {
  constructor(fn) {
    this._fn = fn;
    this._done = false;
  }

  dispose() {
    if (this._done) return;
    this._done = true;
    try { this._fn(); } catch (_) { /* unwind must not throw */ }
  }
}

/** Registry of teardown fns — LIFO unwind on shutdown (inner resources first). */
export function createShutdownRegistry() {
  const stack = [];
  let shut = false;
  return {
    /** Register a cleanup; returns an unregister fn. Ignored after shutdown(). */
    register(fn) {
      if (shut) {
        try { fn(); } catch (_) {}
        return () => {};
      }
      stack.push(fn);
      return () => {
        const i = stack.indexOf(fn);
        if (i >= 0) stack.splice(i, 1);
      };
    },
    /** RAII guard that auto-unregisters on dispose. */
    guard(fn) {
      const unreg = this.register(fn);
      return new ScopedCleanup(unreg);
    },
    shutdown() {
      if (shut) return;
      shut = true;
      while (stack.length) {
        const fn = stack.pop();
        try { fn(); } catch (_) {}
      }
    },
    get isShutdown() { return shut; },
  };
}

/**
 * Interval loop with structured cancellation and a single exit path.
 * Returns { stop, [Symbol.dispose] } — call stop() or let a ScopedCleanup own it.
 */
export function createScheduledLoop({ tick, intervalMs, token = null, onError = null }) {
  let timerId = null;
  let running = true;

  const stop = () => {
    running = false;
    if (timerId != null) {
      clearTimeout(timerId);
      timerId = null;
    }
  };

  if (token) token.onCancel(stop);

  const schedule = () => {
    if (!running || token?.isCancelled) return;
    timerId = setTimeout(async () => {
      timerId = null;
      if (!running || token?.isCancelled) return;
      try {
        await tick();
      } catch (e) {
        onError?.(e);
      }
      schedule();
    }, intervalMs);
  };

  schedule();
  return {
    stop,
    [Symbol.dispose]() { stop(); },
  };
}

/**
 * Promise timeout with optional cancellation — rejects with TimeoutError or
 * AbortError (cancel wins over timeout). Clears the timer on settle/cancel.
 */
export function withTimeout(promise, ms, token = null) {
  if (token?.isCancelled) {
    return Promise.reject(new DOMException("cancelled", "AbortError"));
  }
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (fn, val) => {
      if (settled) return;
      settled = true;
      clearTimeout(timerId);
      offCancel?.();
      fn(val);
    };
    const timerId = setTimeout(
      () => finish(reject, Object.assign(new Error(`timeout after ${ms}ms`), { name: "TimeoutError" })),
      ms,
    );
    const offCancel = token?.onCancel(() => {
      finish(reject, new DOMException("cancelled", "AbortError"));
    });
    Promise.resolve(promise)
      .then((v) => finish(resolve, v))
      .catch((e) => finish(reject, e));
  });
}

/** One-shot delay that respects cancellation; returns false if cancelled before fire. */
export function defer(ms, token = null) {
  if (token?.isCancelled) return Promise.resolve(false);
  return new Promise((resolve) => {
    let timerId = null;
    const off = token?.onCancel(() => {
      clearTimeout(timerId);
      resolve(false);
    });
    timerId = setTimeout(() => {
      off?.();
      resolve(!token?.isCancelled);
    }, ms);
  });
}
