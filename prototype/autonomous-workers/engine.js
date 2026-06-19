/**
 * Autonomous Workers — client-side simulation of team_delegate / Bridge spine.
 * Mirrors PRD §5 (MVP scope) + §10 success metrics for the HTML prototype.
 * No network, no Tauri — in-memory run dir + event bus for animation.
 */
(function (global) {
  'use strict';

  const COMPLETION_SENTINEL = '## BOUNDARIES';
  const DEFAULT_CAP = 3;
  const DEFAULT_WORKER_TIMEOUT_MS = 12_000;
  const DEFAULT_TICK_MS = 400;
  /** Tier-2 loop limits — mirror app/src/loop-core.js */
  const LOOP_MAX_IN_FLIGHT = 1;
  const LOOP_MAX_CONCURRENT = 3;
  const AUTONOMY = { L0: 0, L1: 1, L2: 2, L3: 3 };

  /** @type {Set<string>} */
  const ALLOWLIST = new Set([
    'read',
    'grep',
    'list_dir',
    'write_file',
    'edit_file',
    'run_tests',
    'git_status',
    'git_diff',
  ]);

  function sleep(ms) {
    return new Promise((r) => setTimeout(r, ms));
  }

  function uid(prefix) {
    return `${prefix}-${Math.random().toString(36).slice(2, 8)}`;
  }

  /** Match lib.rs normalize_input (single literal line + trailing \n). */
  function normalizeInput(text) {
    let trimmed = text;
    if (trimmed.endsWith('\n')) trimmed = trimmed.slice(0, -1);
    if (trimmed.endsWith('\r')) trimmed = trimmed.slice(0, -1);
    if (/[\n\r]/.test(trimmed)) {
      throw new Error('interior newline rejected (input must be a single line)');
    }
    if (/[\x00-\x1f\x7f-\x9f]/.test(trimmed)) {
      throw new Error('control character rejected (input must be literal single-line text)');
    }
    return `${trimmed}\n`;
  }

  function mockOrchestrateSplit(goal, workerIds) {
    const n = workerIds.length;
    if (n === 0) return [];
    const base = goal.trim() || 'delegated goal';
    const chunks = [
      `Research / scout slice of: ${base}`,
      `Implement / code slice of: ${base}`,
      `Verify / test slice of: ${base}`,
      `Synthesize / doc slice of: ${base}`,
    ];
    return workerIds.map((id, i) => ({
      id,
      task: chunks[i % chunks.length],
    }));
  }

  function buildWorkerReport(id, subtask, opts = {}) {
    const partial = opts.partial === true;
    let body = `# Worker ${id}\n\n## Task\n${subtask}\n\n## Progress\nSimulated fan-in artifact for prototype.\n\n`;
    if (!partial) body += `${COMPLETION_SENTINEL}\n`;
    return body;
  }

  function oneLineDigest(finalPath, workerCount, timedOut) {
    const hint = timedOut.length ? `; ${timedOut.length} timed out` : '';
    return `[delegate] merged ${workerCount} worker(s) → ${finalPath}${hint}`;
  }

  class DelegateEngine {
    constructor() {
      this._listeners = new Map();
      this.reset();
    }

    reset() {
      this._config = {
        maxConcurrent: DEFAULT_CAP,
        workerTimeoutMs: DEFAULT_WORKER_TIMEOUT_MS,
        tickMs: DEFAULT_TICK_MS,
        autonomyCeiling: AUTONOMY.L2,
        simChunkMs: 350,
      };
      /** @type {Map<string, {kind:'human'|'parent', working:boolean}>} */
      this._panes = new Map();
      /** @type {import('./engine-types').RunState | null} */
      this._run = null;
      this._needsHuman = [];
      this._seq = 0;
      this._humanSpawnQueue = [];
      this._eventLog = [];
    }

    configure(patch) {
      Object.assign(this._config, patch);
      this._emit('config', { ...this._config });
    }

    getState() {
      return {
        config: { ...this._config },
        run: this._run ? structuredClone(this._run) : null,
        needsHuman: [...this._needsHuman],
        panes: Object.fromEntries(this._panes),
        autonomyCeiling: this._ceilingLabel(),
        agentWorking: this._agentWorkingCount(),
        humanWorking: this._humanWorkingCount(),
        workerBudget: this._workerBudget(),
      };
    }

    registerHumanPane(id) {
      this._panes.set(id, { kind: 'human', working: false });
    }

    registerParentPane(id) {
      this._panes.set(id, { kind: 'parent', working: true });
    }

    on(event, fn) {
      if (!this._listeners.has(event)) this._listeners.set(event, new Set());
      this._listeners.get(event).add(fn);
      return () => this.off(event, fn);
    }

    off(event, fn) {
      this._listeners.get(event)?.delete(fn);
    }

    getNeedsHumanQueue() {
      return [...this._needsHuman];
    }

    getEventLog() {
      return [...this._eventLog];
    }

    /**
     * team_delegate — full spine (PRD §5 / Appendix).
     * @param {{ parentId: string, goal: string, maxWorkers?: number, depth?: number, sim?: object }} opts
     */
    async team_delegate(opts) {
      const parentId = opts.parentId;
      const goal = (opts.goal || '').trim();
      const depth = opts.depth ?? 1;
      const requested = Math.max(1, opts.maxWorkers ?? 2);
      const sim = opts.sim || {};

      if (!parentId || !this._panes.has(parentId)) {
        throw new Error(`unknown parent pane: ${parentId}`);
      }
      if (!goal) throw new Error('empty goal');
      if (depth !== 1) throw new Error('prototype pins depth=1');
      if (this._config.autonomyCeiling < AUTONOMY.L1) {
        throw new Error('autonomy_ceiling L0: delegate refused (suggest-only)');
      }
      if (this._run && this._run.phase !== 'done' && this._run.phase !== 'error') {
        throw new Error('delegate already in flight');
      }

      const runId = uid('run');
      const runDir = `bridge/${runId}`;
      const run = {
        id: runId,
        dir: runDir,
        parentId,
        goal,
        depth,
        phase: 'bridge_new_run',
        manifest: { panes: [], parent_id: parentId, depth },
        artifacts: {},
        workers: [],
        dispatches: [],
        timedOut: [],
        dead: [],
        startedAt: Date.now(),
        parentLine: null,
      };
      this._run = run;
      this._emit('run:started', { runId, parentId, goal });
      this._log('bridge_new_run', { dir: runDir });

      await sleep(this._config.tickMs);

      const spawnCount = this._clampWorkerSpawn(requested);
      this._log('spawn_first', { requested, admitted: spawnCount, workerBudget: this._workerBudget() });
      run.phase = 'spawning';
      this._emit('workers:spawning', { count: spawnCount });

      const workerIds = [];
      for (let i = 0; i < spawnCount; i++) {
        const wid = uid('ws-worker');
        const worker = {
          id: wid,
          kind: 'agent',
          invisible: true,
          alive: true,
          subtask: null,
          bytes: 0,
          complete: false,
          report: '',
          startedAt: Date.now(),
          simProfile: sim.workers?.[i] || null,
        };
        run.workers.push(worker);
        workerIds.push(wid);
        run.manifest.panes.push(wid);
        this._emit('worker:spawned', { id: wid, index: i });
        await sleep(this._config.tickMs / 2);
      }

      run.artifacts['manifest.json'] = JSON.stringify(run.manifest, null, 2);
      this._emit('manifest:written', { manifest: { ...run.manifest } });

      run.phase = 'orchestrating';
      this._emit('orchestrate:started', { workerIds });
      const dispatches = mockOrchestrateSplit(goal, workerIds);
      if (dispatches.length === 0) {
        run.phase = 'error';
        throw new Error('orchestrate_sync: no live panes to orchestrate');
      }
      run.dispatches = dispatches;
      for (const d of dispatches) {
        const w = run.workers.find((x) => x.id === d.id);
        if (w) w.subtask = d.task;
        this._emit('orchestrate:dispatched', { id: d.id, task: d.task });
        await sleep(this._config.tickMs / 3);
      }
      this._log('send_to_panes', { count: dispatches.length });

      run.phase = 'working';
      const writeJobs = run.workers.map((w) => this._simulateWorkerWrite(w, sim));
      await Promise.all(writeJobs);

      run.phase = 'polling';
      await this._pollUntilSettled(sim);

      run.phase = 'synthesizing';
      this._emit('synthesize:started', { dir: runDir });
      const finalBody = this._mockBridgeSynthesize(run);
      run.artifacts['final.md'] = finalBody;
      for (const w of run.workers) {
        if (w.alive) run.artifacts[`${w.id}.md`] = w.report;
      }
      this._emit('synthesize:done', { path: `${runDir}/final.md`, bytes: finalBody.length });

      run.phase = 'closing';
      const digest = oneLineDigest(`${runDir}/final.md`, run.workers.length, run.timedOut);
      const line = normalizeInput(digest);
      run.parentLine = line;
      this._emit('parent:line', { parentId, line, path: `${runDir}/final.md` });
      this._log('write_to_pane', { parentId, line: line.trimEnd() });

      for (const w of run.workers) {
        w.alive = false;
        this._emit('worker:retired', { id: w.id });
      }

      run.phase = 'done';
      this._emit('run:done', {
        runId,
        parentLine: line,
        timedOut: [...run.timedOut],
        needsHuman: this._needsHuman.length,
      });
      return { runId, parentLine: line, finalPath: `${runDir}/final.md` };
    }

    /** Human-initiated spawn — FR-7 non-starvation (preempts worker admission). */
    async humanSpawn(humanId) {
      if (!this._panes.has(humanId)) this.registerHumanPane(humanId);
      const pane = this._panes.get(humanId);
      const total = this._humanWorkingCount() + this._agentWorkingCount();
      if (total >= this._config.maxConcurrent) {
        this._emit('fairness:human_preempt', { humanId, total, cap: this._config.maxConcurrent });
        this._log('human_preempt', { humanId });
      }
      pane.working = true;
      this._emit('human:spawned', { id: humanId });
      return { admitted: true, id: humanId };
    }

    humanStop(humanId) {
      const p = this._panes.get(humanId);
      if (p) p.working = false;
    }

    /**
     * Worker attempts an action; non-allowlisted → needs_human (FR-11).
     */
    deferWorkerAction(workerId, action) {
      const run = this._run;
      const w = run?.workers.find((x) => x.id === workerId);
      if (!w || !w.alive) return { deferred: false, reason: 'no worker' };
      if (ALLOWLIST.has(action)) {
        this._emit('worker:action', { workerId, action, allowed: true });
        return { deferred: false, allowed: true };
      }
      const item = {
        id: uid('nh'),
        workerId,
        action,
        since: Date.now(),
        resolved: false,
      };
      this._needsHuman.push(item);
      this._emit('needs_human', { ...item });
      this._log('needs_human', { workerId, action });
      return { deferred: true, item };
    }

    resolveNeedsHuman(id, approval = 'approved') {
      const idx = this._needsHuman.findIndex((x) => x.id === id);
      if (idx < 0) return false;
      this._needsHuman[idx].resolved = true;
      this._needsHuman[idx].resolution = approval;
      this._emit('needs_human:resolved', { id, approval });
      return true;
    }

    /** FR-14 kill-switch: ceiling → L0, kill Agent workers only. */
    killSwitch() {
      this._config.autonomyCeiling = AUTONOMY.L0;
      const killed = [];
      if (this._run) {
        for (const w of this._run.workers) {
          if (w.alive && w.kind === 'agent') {
            w.alive = false;
            w.complete = false;
            killed.push(w.id);
            this._emit('worker:killed', { id: w.id });
          }
        }
      }
      this._emit('kill_switch', { ceiling: 'L0', killed });
      this._log('kill_switch', { killed });
      return { ceiling: 'L0', killed };
    }

    /**
     * Automated PRD §5 spine + §10 metric checks (fast, no UI).
     */
    async verify(options = {}) {
      const fast = options.fast !== false;
      const prev = { ...this._config };
      if (fast) {
        this.configure({
          tickMs: 20,
          simChunkMs: 10,
          workerTimeoutMs: 200,
        });
      }

      const results = [];
      const assert = (name, ok, detail = '') => {
        results.push({ name, ok, detail });
      };

      this.reset();
      this.registerParentPane('parent-verify');
      this.registerHumanPane('human-verify');

      const order = [];
      const unsub = [
        this.on('worker:spawned', () => order.push('spawn')),
        this.on('orchestrate:started', () => order.push('orchestrate')),
        this.on('synthesize:started', () => order.push('synthesize')),
        this.on('parent:line', () => order.push('parent_line')),
      ];

      const out = await this.team_delegate({
        parentId: 'parent-verify',
        goal: 'verify spine',
        maxWorkers: 2,
      });

      assert('spine: spawn before orchestrate', order.indexOf('spawn') < order.indexOf('orchestrate'));
      assert('spine: synthesize before parent line', order.indexOf('synthesize') < order.indexOf('parent_line'));
      assert('spine: final.md artifact', Boolean(this._run?.artifacts['final.md']));
      assert('spine: manifest parent_id', this._run?.manifest.parent_id === 'parent-verify');
      assert('spine: one normalized parent line', out.parentLine.endsWith('\n') && !out.parentLine.includes('\n\n'));
      assert('spine: worker reports have sentinel', this._run.workers.every((w) => w.report.includes(COMPLETION_SENTINEL)));

      this.reset();
      this.registerParentPane('parent-fair');
      const clamped = this._clampWorkerSpawn(99);
      assert('fairness: worker spawn ≤ cap-1', clamped <= this._config.maxConcurrent - 1);

      this.reset();
      this.registerHumanPane('human-a');
      for (let i = 0; i < this._config.maxConcurrent; i++) {
        await this.humanSpawn(`human-fill-${i}`);
      }
      const h = await this.humanSpawn('human-a');
      assert('fairness: human spawn admits when cap full', h.admitted === true);

      this.reset();
      this.registerParentPane('parent-nh');
      await this.team_delegate({
        parentId: 'parent-nh',
        goal: 'safety',
        maxWorkers: 1,
        sim: { workers: [{ deferAction: 'git_push' }] },
      });
      assert('safety: non-allowlisted → needs_human', this._needsHuman.length === 1);

      this.reset();
      this.registerParentPane('parent-ks');
      this.registerHumanPane('human-ks');
      await this.humanSpawn('human-ks');
      /** @type {{ ceiling: string, killed: string[] } | null} */
      let ks = null;
      const offKsSpawn = this.on('worker:spawned', () => {
        if (!ks && this._run?.workers.length >= 2) {
          ks = this.killSwitch();
        }
      });
      await this.team_delegate({
        parentId: 'parent-ks',
        goal: 'kill test',
        maxWorkers: 2,
        sim: { workers: [{ hang: true }, { hang: true }] },
      });
      offKsSpawn();
      assert('kill-switch: ceiling L0', this._config.autonomyCeiling === AUTONOMY.L0);
      assert('kill-switch: kills agents only', Boolean(ks) && ks.killed.length === 2);
      assert('kill-switch: human pane untouched', this._panes.get('human-ks')?.working === true);

      this.reset();
      this.registerParentPane('parent-to');
      await this.team_delegate({
        parentId: 'parent-to',
        goal: 'timeout wedge',
        maxWorkers: 2,
        sim: { workers: [{ hang: true }, {}] },
      });
      assert('no-wedge: run completes with timeout', this._run?.phase === 'done');
      assert('no-wedge: timed out worker recorded', this._run.timedOut.length >= 1);
      assert('no-wedge: still fan-in parent line', Boolean(this._run?.parentLine));

      unsub.forEach((u) => u());
      this.configure(prev);

      const pass = results.every((r) => r.ok);
      return { pass, results };
    }

    // ——— internals ———

    _workerBudget() {
      return Math.max(1, this._config.maxConcurrent - 1);
    }

    _agentWorkingCount() {
      if (!this._run) return 0;
      return this._run.workers.filter((w) => w.alive).length;
    }

    _humanWorkingCount() {
      let n = 0;
      for (const [, p] of this._panes) {
        if (p.kind === 'human' && p.working) n++;
      }
      return n;
    }

    _clampWorkerSpawn(requested) {
      const budget = this._workerBudget();
      const admitted = Math.min(requested, budget, 3);
      if (admitted < requested) {
        this._emit('fairness:clamped', { requested, admitted, budget });
      }
      return Math.max(1, admitted);
    }

    _ceilingLabel() {
      const c = this._config.autonomyCeiling;
      return Object.keys(AUTONOMY).find((k) => AUTONOMY[k] === c) || 'L?';
    }

    async _simulateWorkerWrite(worker, sim) {
      const profile = worker.simProfile || {};
      if (profile.deferAction) {
        this.deferWorkerAction(worker.id, profile.deferAction);
      }

      if (profile.hang) {
        this._emit('worker:writing', { id: worker.id, hang: true });
        return;
      }

      const chunks = 3;
      worker.report = `# Worker ${worker.id}\n\n## Task\n${worker.subtask || '…'}\n\n`;
      for (let i = 0; i < chunks; i++) {
        if (!worker.alive) return;
        worker.report += `Chunk ${i + 1}…\n`;
        worker.bytes = worker.report.length;
        this._emit('worker:bytes', { id: worker.id, bytes: worker.bytes });
        await sleep(this._config.simChunkMs);
      }
      if (!worker.alive) return;
      worker.report += `\n${COMPLETION_SENTINEL}\n`;
      worker.bytes = worker.report.length;
      worker.complete = true;
      this._emit('worker:complete', { id: worker.id, bytes: worker.bytes });
    }

    async _pollUntilSettled(_sim) {
      const deadline = this._config.workerTimeoutMs;
      const start = Date.now();
      const tickMs = this._config.tickMs;
      const wakeEvents = ['worker:complete', 'worker:timeout', 'worker:killed', 'worker:bytes'];
      let loopMetrics = { ticks: 0, wakes: 0, timedOut: false };

      const readySnapshot = () => {
        const ready = this._bridgeReady();
        this._emit('bridge:ready', { panes: ready });
        loopMetrics.ticks += 1;
        return ready;
      };

      const allSettled = (ready) => ready.every((p) => p.complete || p.dead || p.timedOut);

      const applyDeadlineTimeouts = (ready) => {
        for (const p of ready) {
          if (!p.complete && !p.dead) {
            const w = this._run.workers.find((x) => x.id === p.id);
            if (w) {
              w.alive = false;
              this._run.timedOut.push(p.id);
              this._emit('worker:timeout', { id: p.id });
            }
          }
        }
        loopMetrics.timedOut = true;
        this._emit('loop:metrics', { phase: 'polling', ...loopMetrics });
      };

      return new Promise((resolve) => {
        let timer = null;
        let done = false;
        const unsubs = wakeEvents.map((ev) => this.on(ev, () => {
          loopMetrics.wakes += 1;
          tick(true);
        }));

        const finish = () => {
          if (done) return;
          done = true;
          if (timer) clearTimeout(timer);
          unsubs.forEach((u) => u());
          this._emit('loop:metrics', { phase: 'polling', ...loopMetrics });
          resolve();
        };

        const tick = (fromEvent = false) => {
          if (done) return;
          const ready = readySnapshot();
          if (allSettled(ready)) { finish(); return; }
          if (Date.now() - start > deadline) {
            applyDeadlineTimeouts(ready);
            finish();
            return;
          }
          if (fromEvent && timer) {
            clearTimeout(timer);
            timer = setTimeout(() => tick(false), tickMs);
          }
        };

        timer = setTimeout(function poll() {
          tick(false);
          if (!done) timer = setTimeout(poll, tickMs);
        }, 0);
      });
    }

    _bridgeReady() {
      const run = this._run;
      if (!run) return [];
      const now = Date.now();
      return run.workers.map((w) => {
        const timedOut = run.timedOut.includes(w.id);
        const dead = !w.alive && !w.complete;
        const complete = w.complete && w.report.includes(COMPLETION_SENTINEL);
        return {
          id: w.id,
          bytes: w.bytes,
          complete,
          dead,
          timedOut,
          elapsed: now - w.startedAt,
        };
      });
    }

    _mockBridgeSynthesize(run) {
      const parts = run.workers.map((w) => {
        const body = w.report.trim() || `(no report — ${w.id} timed out or killed)`;
        return `### ${w.id}\n\n${body}`;
      });
      return `# final.md\n\n## Goal\n${run.goal}\n\n## Merged worker reports\n\n${parts.join('\n\n---\n\n')}\n`;
    }

    _emit(event, payload) {
      this._eventLog.push({ t: Date.now(), event, payload });
      const set = this._listeners.get(event);
      if (set) {
        for (const fn of set) {
          try {
            fn(payload);
          } catch (e) {
            console.error('[delegateEngine]', event, e);
          }
        }
      }
      const all = this._listeners.get('*');
      if (all) {
        for (const fn of all) {
          try {
            fn(event, payload);
          } catch (e) {
            console.error('[delegateEngine:*]', event, e);
          }
        }
      }
    }

    _log(phase, detail) {
      this._emit('log', { phase, detail, seq: ++this._seq });
    }
  }

  const engine = new DelegateEngine();
  global.delegateEngine = engine;

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = { DelegateEngine, normalizeInput, COMPLETION_SENTINEL, ALLOWLIST };
  }
})(typeof window !== 'undefined' ? window : globalThis);
