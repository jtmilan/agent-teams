import { describe, expect, it } from "vitest";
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
