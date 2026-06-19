import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import {
  shouldSkipTick,
  clampConcurrent,
  createLoopMetrics,
  recordTick,
  recordSkip,
  recordWake,
  metricsSnapshot,
  waitUntil,
  createPollLoop,
  DEFAULT_MAX_IN_FLIGHT,
  DEFAULT_MAX_CONCURRENT,
  QUEUE_POLL_MS,
  BRIDGE_POLL_MS,
  CancellationToken,
  ScopedCleanup,
  createShutdownRegistry,
  createScheduledLoop,
  withTimeout,
  defer,
} from "./loop-core.js";

describe("shouldSkipTick", () => {
  it("skips when inFlight >= maxInFlight", () => {
    expect(shouldSkipTick({ inFlight: 0, maxInFlight: 1 })).toBe(false);
    expect(shouldSkipTick({ inFlight: 1, maxInFlight: 1 })).toBe(true);
    expect(shouldSkipTick({ inFlight: 2, maxInFlight: 1 })).toBe(true);
  });
});

describe("clampConcurrent", () => {
  it("clamps to [1, maxConcurrent]", () => {
    expect(clampConcurrent(0)).toBe(1);
    expect(clampConcurrent(-3)).toBe(1);
    expect(clampConcurrent(999, 8)).toBe(8);
    expect(clampConcurrent(4.7, 8)).toBe(4);
  });
});

describe("metrics", () => {
  it("records ticks, skips, wakes", () => {
    const m = createLoopMetrics("test");
    recordTick(m, 12);
    recordSkip(m);
    recordWake(m);
    expect(m.ticks).toBe(1);
    expect(m.skips).toBe(1);
    expect(m.wakes).toBe(1);
    expect(m.lastDurationMs).toBe(12);
    expect(metricsSnapshot(m)).toEqual({ ...m });
  });
});

describe("waitUntil", () => {
  it("resolves immediately when predicate is true", async () => {
    const r = await waitUntil({
      predicate: () => true,
      deadlineMs: 1000,
      now: () => 0,
      sleep: () => Promise.resolve(),
    });
    expect(r).toEqual({ settled: true, timedOut: false, elapsedMs: 0 });
  });

  it("times out when predicate never becomes true", async () => {
    let t = 0;
    const r = await waitUntil({
      predicate: () => false,
      deadlineMs: 100,
      tickMs: 50,
      now: () => t,
      sleep: (ms) => { t += ms; return Promise.resolve(); },
    });
    expect(r.settled).toBe(false);
    expect(r.timedOut).toBe(true);
  });

  it("event subscribe can settle before the next sleep", async () => {
    let t = 0;
    let ready = false;
    const r = await waitUntil({
      predicate: () => ready,
      deadlineMs: 500,
      tickMs: 200,
      subscribe: (cb) => {
        ready = true;
        cb();
        return () => {};
      },
      now: () => t,
      sleep: (ms) => { t += ms; return Promise.resolve(); },
    });
    expect(r.settled).toBe(true);
    expect(r.timedOut).toBe(false);
  });
});

describe("createPollLoop", () => {
  it("runs handler on start and respects interval", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const loop = createPollLoop({
      name: "t",
      intervalMs: 30,
      handler,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    expect(calls).toBeGreaterThanOrEqual(1);
    await new Promise((r) => setTimeout(r, 35));
    expect(calls).toBeGreaterThanOrEqual(2);
    loop.dispose();
  });

  it("backpressure skips overlapping ticks", async () => {
    let release;
    let calls = 0;
    const handler = () => new Promise((r) => { release = r; calls += 1; });
    const loop = createPollLoop({
      name: "bp",
      intervalMs: 20,
      maxInFlight: DEFAULT_MAX_IN_FLIGHT,
      handler,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    expect(calls).toBe(1);
    await new Promise((r) => setTimeout(r, 25));
    expect(loop.snapshot().skips).toBeGreaterThanOrEqual(1);
    release();
    await new Promise((r) => setTimeout(r, 5));
    loop.dispose();
  });

  it("wake schedules an immediate tick", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const loop = createPollLoop({
      name: "w",
      intervalMs: 500,
      handler,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    const before = calls;
    loop.wake();
    await new Promise((r) => setTimeout(r, 5));
    expect(calls).toBeGreaterThan(before);
    expect(loop.snapshot().wakes).toBe(1);
    loop.dispose();
  });

  it("enabled=false skips handler work", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const loop = createPollLoop({
      name: "off",
      intervalMs: 20,
      enabled: () => false,
      handler,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 30));
    expect(calls).toBe(0);
    loop.dispose();
  });
});

describe("cadence constants", () => {
  it("exports queue and bridge poll intervals", () => {
    expect(QUEUE_POLL_MS).toBe(1000);
    expect(BRIDGE_POLL_MS).toBe(2500);
    expect(DEFAULT_MAX_CONCURRENT).toBeGreaterThan(0);
  });
});

// ── cancellation primitives (grafted from p16) ───────────────────────────────

describe("CancellationToken", () => {
  it("starts uncancelled; cancel is idempotent", () => {
    const t = new CancellationToken();
    expect(t.isCancelled).toBe(false);
    t.cancel();
    expect(t.isCancelled).toBe(true);
    t.cancel();
    expect(t.isCancelled).toBe(true);
  });

  it("parent cancel cascades to child", () => {
    const p = new CancellationToken();
    const c = p.child();
    expect(c.isCancelled).toBe(false);
    p.cancel();
    expect(c.isCancelled).toBe(true);
  });

  it("onCancel fires immediately if already cancelled", () => {
    const t = new CancellationToken();
    t.cancel();
    const fn = vi.fn();
    t.onCancel(fn);
    expect(fn).toHaveBeenCalledOnce();
  });

  it("onCancel fires on cancel and unregisters", () => {
    const t = new CancellationToken();
    const fn = vi.fn();
    const off = t.onCancel(fn);
    t.cancel();
    expect(fn).toHaveBeenCalledOnce();
    off();
    fn.mockClear();
    t.cancel();
    expect(fn).not.toHaveBeenCalled();
  });
});

describe("ScopedCleanup", () => {
  it("runs cleanup once on dispose", () => {
    const fn = vi.fn();
    const g = new ScopedCleanup(fn);
    g.dispose();
    g.dispose();
    expect(fn).toHaveBeenCalledOnce();
  });
});

describe("createShutdownRegistry", () => {
  it("unwinds LIFO on shutdown", () => {
    const order = [];
    const r = createShutdownRegistry();
    r.register(() => order.push(1));
    r.register(() => order.push(2));
    r.shutdown();
    expect(order).toEqual([2, 1]);
    expect(r.isShutdown).toBe(true);
  });

  it("guard auto-unregisters on dispose without running", () => {
    const fn = vi.fn();
    const r = createShutdownRegistry();
    const g = r.guard(fn);
    g.dispose();
    r.shutdown();
    expect(fn).not.toHaveBeenCalled();
  });

  it("register after shutdown runs immediately", () => {
    const fn = vi.fn();
    const r = createShutdownRegistry();
    r.shutdown();
    r.register(fn);
    expect(fn).toHaveBeenCalledOnce();
  });
});

describe("createScheduledLoop", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("ticks on interval until stop()", async () => {
    const tick = vi.fn();
    const loop = createScheduledLoop({ tick, intervalMs: 100 });
    await vi.advanceTimersByTimeAsync(50);
    expect(tick).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(60);
    expect(tick).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(100);
    expect(tick).toHaveBeenCalledTimes(2);
    loop.stop();
    await vi.advanceTimersByTimeAsync(200);
    expect(tick).toHaveBeenCalledTimes(2);
  });

  it("token cancel stops further ticks", async () => {
    const token = new CancellationToken();
    const tick = vi.fn();
    createScheduledLoop({ tick, intervalMs: 50, token });
    await vi.advanceTimersByTimeAsync(50);
    expect(tick).toHaveBeenCalledOnce();
    token.cancel();
    await vi.advanceTimersByTimeAsync(200);
    expect(tick).toHaveBeenCalledOnce();
  });

  it("Symbol.dispose stops the loop", async () => {
    const tick = vi.fn();
    const loop = createScheduledLoop({ tick, intervalMs: 50 });
    loop[Symbol.dispose]();
    await vi.advanceTimersByTimeAsync(200);
    expect(tick).not.toHaveBeenCalled();
  });
});

describe("withTimeout", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("resolves before timeout", async () => {
    const p = withTimeout(Promise.resolve(42), 1000);
    await expect(p).resolves.toBe(42);
  });

  it("rejects on timeout", async () => {
    const p = withTimeout(new Promise(() => {}), 50);
    const expectReject = expect(p).rejects.toMatchObject({ name: "TimeoutError" });
    await vi.advanceTimersByTimeAsync(50);
    await expectReject;
  });

  it("cancel rejects with AbortError", async () => {
    const token = new CancellationToken();
    const p = withTimeout(new Promise(() => {}), 5000, token);
    token.cancel();
    await expect(p).rejects.toMatchObject({ name: "AbortError" });
  });
});

describe("defer", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("resolves true after delay when not cancelled", async () => {
    const p = defer(100);
    const expectRes = expect(p).resolves.toBe(true);
    await vi.advanceTimersByTimeAsync(100);
    await expectRes;
  });

  it("resolves false when cancelled before fire", async () => {
    const token = new CancellationToken();
    const p = defer(200, token);
    token.cancel();
    await expect(p).resolves.toBe(false);
  });
});

// ── composition: cancellation-aware createPollLoop (genuinely new behavior) ───

describe("createPollLoop cancellation", () => {
  it("token cancel stops the loop", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const token = new CancellationToken();
    const loop = createPollLoop({
      name: "tok",
      intervalMs: 20,
      handler,
      token,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    expect(calls).toBeGreaterThanOrEqual(1);
    token.cancel();
    const after = calls;
    await new Promise((r) => setTimeout(r, 50));
    expect(calls).toBe(after);
  });

  it("registry shutdown disposes the loop", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const registry = createShutdownRegistry();
    const loop = createPollLoop({
      name: "reg",
      intervalMs: 20,
      handler,
      registry,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    expect(calls).toBeGreaterThanOrEqual(1);
    registry.shutdown();
    const after = calls;
    await new Promise((r) => setTimeout(r, 50));
    expect(calls).toBe(after);
  });

  it("dispose is idempotent under token+registry", async () => {
    let calls = 0;
    const handler = async () => { calls += 1; };
    const token = new CancellationToken();
    const registry = createShutdownRegistry();
    const loop = createPollLoop({
      name: "both",
      intervalMs: 20,
      handler,
      token,
      registry,
      schedule: (fn, ms) => setTimeout(fn, ms),
    });
    loop.start();
    await new Promise((r) => setTimeout(r, 5));
    expect(() => { token.cancel(); registry.shutdown(); loop.dispose(); }).not.toThrow();
    const after = calls;
    await new Promise((r) => setTimeout(r, 50));
    expect(calls).toBe(after);
  });
});
