// Jobs that stopped before their end (power cut, crash, full disk, paused):
// listed on Home to be continued or settled.
import { api, toAzError, type JobOutcome, type PendingJob } from '../api';
import { i18n, t } from '../i18n/index.svelte';
import { jobs, type JobKind } from './jobs.svelte';
import { toasts } from './toasts.svelte';
import { ui } from './ui.svelte';
import { hostBasename } from '../util/tree';

const KIND: Record<PendingJob['kind'], JobKind> = { extract: 'extract', create: 'compress', append: 'edit', split: 'split', join: 'join' };

/** What settling a job without continuing it means for it (the button's label). */
export function settleAction(p: PendingJob): 'discard' | 'leave' | 'finishNow' | 'restore' | 'finish' {
  if (p.kind === 'append') return 'restore';
  if (p.kind === 'split' || p.kind === 'join') return 'finish';
  if (p.moving) return 'finishNow';
  if (p.consuming) return 'leave';
  return 'discard';
}

class PendingStore {
  list = $state<PendingJob[]>([]);
  /** ids being continued or settled right now */
  busy = $state<string[]>([]);

  async refresh() {
    try {
      this.list = await api.pendingJobs();
    } catch {
      /* not available (older backend) */
    }
  }

  /** Continues the most recent job (the one a toast just told about). */
  async resumeLatest() {
    await this.refresh();
    const last = [...this.list].sort((a, b) => b.created - a.created)[0];
    if (last) await this.resume(last);
  }

  async resume(p: PendingJob, password?: string) {
    if (this.busy.includes(p.id)) return;
    const name = hostBasename(p.archive);
    if (p.needsPassword && !password) {
      let typed: string | null = null;
      const ok = await ui.askPassword(name, async (pw) => {
        typed = pw;
      });
      if (!ok || !typed) return;
      password = typed;
    }
    this.busy = [...this.busy, p.id];
    try {
      const out = await jobs.run<JobOutcome>(() => api.resumeJob(p.id, password), KIND[p.kind], name, { pausable: p.consuming || p.moving });
      this.#done(out, name);
    } catch (e) {
      const err = toAzError(e);
      if (err.kind === 'wrongPassword' || err.kind === 'passwordRequired') {
        toasts.error(t('errors.wrongPassword'), name);
      } else if (err.kind === 'cancelled' || err.kind === 'paused') {
        toasts.info(t('toast.paused'));
      } else {
        toasts.error(t(`errors.${err.kind}` as 'errors.other'), err.kind === 'diskFull' ? t('toast.diskFull') : err.message);
      }
    } finally {
      this.busy = this.busy.filter((id) => id !== p.id);
      await this.refresh();
    }
  }

  #done(out: JobOutcome | null, name: string) {
    if (!out) return;
    switch (out.kind) {
      case 'extract':
        if (out.archiveRemoved) toasts.success(t('extract.savedToast', { name, size: i18n.size(out.freedBytes ?? 0) }), { label: t('common.showInFolder'), run: () => void api.revealPath(out.dest) });
        else toasts.success(t('pending.resumed'), { label: t('common.showInFolder'), run: () => void api.revealPath(out.dest) });
        if (out.warnings.length) toasts.error(t('pending.warnings', { count: out.warnings.length }), out.warnings.slice(0, 3).join('\n'));
        break;
      case 'create':
        toasts.success(t('pending.resumed'), { label: t('common.showInFolder'), run: () => void api.revealPath(out.output) });
        break;
      case 'restored':
        toasts.success(t('pending.restored', { name }));
        break;
      default:
        toasts.success(t('pending.resumed'));
    }
  }

  async settle(p: PendingJob) {
    if (this.busy.includes(p.id)) return;
    const action = settleAction(p);
    const texts = { discard: 'pending.discardText', leave: 'pending.leaveText', finishNow: 'pending.finishNowText', restore: 'pending.restoreText', finish: 'pending.finishText' } as const;
    const ok = await ui.confirm({
      title: t('pending.settleTitle'),
      text: t(texts[action]),
      confirmLabel: t(`pending.${action}`),
      danger: action === 'discard' || action === 'leave',
    });
    if (!ok) return;
    const name = hostBasename(p.archive);
    // Rebuilding what is left of an encrypted 7z needs its password.
    let password: string | undefined;
    if (p.needsPassword && p.consuming) {
      let typed: string | null = null;
      const given = await ui.askPassword(name, async (pw) => {
        typed = pw;
      });
      if (!given || !typed) return;
      password = typed;
    }
    this.busy = [...this.busy, p.id];
    try {
      await jobs.run(() => api.discardJob(p.id, password), KIND[p.kind], name);
      toasts.success(t('pending.settled'));
    } catch (e) {
      const err = toAzError(e);
      toasts.error(t(`errors.${err.kind}` as 'errors.other'), err.message);
    } finally {
      this.busy = this.busy.filter((id) => id !== p.id);
      await this.refresh();
    }
  }
}

export const pending = new PendingStore();
