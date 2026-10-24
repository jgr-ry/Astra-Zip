// Tracks background jobs through the job://progress|done|error|conflict events.
import { api, type AzError, type Conflict, type ConflictChoice, type ProgressSnapshot } from '../api';

export type JobKind = 'extract' | 'compress' | 'test' | 'edit' | 'convert' | 'repair' | 'hash' | 'benchmark' | 'split' | 'join' | 'scan' | 'find';
export type JobStatus = 'running' | 'conflict' | 'done' | 'error';

export interface Job {
  id: number;
  kind: JobKind;
  /** name shown in the HUD title ("Proyecto Aurora.zip") */
  name: string;
  status: JobStatus;
  progress: ProgressSnapshot | null;
  conflict: Conflict | null;
  error: AzError | null;
  result: unknown;
  startedAt: number;
  /** hidden from the HUD (tools that render their own progress) */
  silent: boolean;
  /** stopping keeps its place (it can be continued): the button says Pause */
  pausable: boolean;
  collapsed: boolean;
}

interface Waiter {
  resolve: (r: unknown) => void;
  reject: (e: AzError) => void;
}

type Buffered =
  | { t: 'progress'; p: ProgressSnapshot }
  | { t: 'done'; r: unknown }
  | { t: 'error'; e: AzError }
  | { t: 'conflict'; c: Conflict };

class Jobs {
  list = $state<Job[]>([]);
  #waiters = new Map<number, Waiter>();
  /** Events for job ids not tracked (yet): kept a short while, then dropped
   * (other windows' jobs also arrive here). */
  #buffer = new Map<number, { at: number; events: Buffered[] }>();
  #started = false;
  /** wall time of the most recently finished job */
  lastElapsedMs = 0;

  /** Visible jobs in the HUD. */
  get visible() {
    return this.list.filter((j) => !j.silent);
  }
  /** The first job waiting for a conflict answer. */
  get pendingConflict(): Job | null {
    return this.list.find((j) => j.status === 'conflict') ?? null;
  }

  async start() {
    if (this.#started) return;
    this.#started = true;
    await api.listen('job://progress', ({ jobId, progress }) => this.#apply(jobId, { t: 'progress', p: progress }));
    await api.listen('job://done', ({ jobId, result }) => this.#apply(jobId, { t: 'done', r: result }));
    await api.listen('job://error', ({ jobId, error }) => this.#apply(jobId, { t: 'error', e: error }));
    await api.listen('job://conflict', ({ jobId, conflict }) => this.#apply(jobId, { t: 'conflict', c: conflict }));
    // Files dropped from a drag-out are extracted by a job the UI didn't start.
    await api.listen('app://drag-job', ({ jobId, name }) => {
      this.track(jobId, 'extract', name).catch((e) => this.onBackgroundError?.(e));
    });
  }

  /** Reports failures of jobs started outside the UI (set by the actions module). */
  onBackgroundError: ((e: unknown) => void) | null = null;

  /**
   * Registers a job id returned by a command and resolves with its result
   * (rejects with the AzError on failure/cancel).
   */
  track<T = unknown>(jobId: number, kind: JobKind, name: string, opts: { silent?: boolean; pausable?: boolean } = {}): Promise<T> {
    const job: Job = {
      id: jobId,
      kind,
      name,
      status: 'running',
      progress: null,
      conflict: null,
      error: null,
      result: null,
      startedAt: performance.now(),
      silent: opts.silent ?? false,
      pausable: opts.pausable ?? false,
      collapsed: false,
    };
    this.list = [...this.list, job];
    const p = new Promise<T>((resolve, reject) => {
      this.#waiters.set(jobId, { resolve: resolve as (r: unknown) => void, reject });
    });
    const buffered = this.#buffer.get(jobId);
    if (buffered) {
      this.#buffer.delete(jobId);
      for (const b of buffered.events) this.#apply(jobId, b);
    }
    return p;
  }

  /** Convenience: run a command that returns a job id and track it. */
  async run<T = unknown>(start: () => Promise<number>, kind: JobKind, name: string, opts: { silent?: boolean; pausable?: boolean } = {}): Promise<T> {
    const id = await start();
    return this.track<T>(id, kind, name, opts);
  }

  get(id: number) {
    return this.list.find((j) => j.id === id);
  }

  async cancel(id: number) {
    await api.cancelJob(id);
  }

  async answer(id: number, choice: ConflictChoice, applyToAll: boolean) {
    const j = this.get(id);
    if (j) {
      j.status = 'running';
      j.conflict = null;
    }
    await api.answerConflict(id, choice, applyToAll);
  }

  toggleCollapsed(id: number) {
    const j = this.get(id);
    if (j) j.collapsed = !j.collapsed;
  }

  #apply(jobId: number, ev: Buffered) {
    const job = this.list.find((j) => j.id === jobId);
    if (!job) {
      // event arrived before `track` (the command promise has not resolved yet)
      const now = Date.now();
      const entry = this.#buffer.get(jobId) ?? { at: now, events: [] };
      // Only the last progress matters; the end events are kept.
      if (ev.t === 'progress') entry.events = entry.events.filter((b) => b.t !== 'progress');
      entry.events.push(ev);
      this.#buffer.set(jobId, entry);
      for (const [id, b] of this.#buffer) if (now - b.at > 15_000) this.#buffer.delete(id);
      return;
    }
    switch (ev.t) {
      case 'progress':
        job.progress = ev.p;
        break;
      case 'conflict':
        job.status = 'conflict';
        job.conflict = ev.c;
        break;
      case 'done':
        job.status = 'done';
        job.result = ev.r;
        this.#finish(jobId, (w) => w.resolve(ev.r));
        break;
      case 'error':
        job.status = 'error';
        job.error = ev.e;
        this.#finish(jobId, (w) => w.reject(ev.e));
        break;
    }
  }

  #finish(jobId: number, settle: (w: Waiter) => void) {
    const job = this.get(jobId);
    if (job) this.lastElapsedMs = job.progress?.elapsedMs || performance.now() - job.startedAt;
    const w = this.#waiters.get(jobId);
    this.#waiters.delete(jobId);
    // keep the finished card visible for a moment so the bar reaches 100 %
    setTimeout(() => {
      this.list = this.list.filter((j) => j.id !== jobId);
    }, 450);
    if (w) settle(w);
  }
}

export const jobs = new Jobs();

/** 0..1 progress of a job, by bytes (falls back to files). */
export function fraction(p: ProgressSnapshot | null): number {
  if (!p) return 0;
  if (p.bytesTotal > 0) return Math.min(1, p.bytesDone / p.bytesTotal);
  if (p.filesTotal > 0) return Math.min(1, p.filesDone / p.filesTotal);
  return 0;
}
