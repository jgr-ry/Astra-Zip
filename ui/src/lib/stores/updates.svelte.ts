// Update flow: info, check, download/install progress, and the background notice.
import { api, type UpdateInfo, type UpdateManifest, type UpdateProgress } from '../api';
import { toasts } from './toasts.svelte';
import { ui, type View } from './ui.svelte';
import { t } from '../i18n/index.svelte';

export type UpdateState =
  | { s: 'idle' }
  | { s: 'checking' }
  | { s: 'upToDate' }
  | { s: 'available'; m: UpdateManifest }
  | { s: 'downloading'; m: UpdateManifest; done: number; total: number | null }
  | { s: 'installing'; m: UpdateManifest }
  | { s: 'error'; code: string; during: 'check' | 'install'; m?: UpdateManifest };

const KNOWN_ERRORS = ['network', 'server', 'noBuild', 'noRelease', 'unsupported', 'busy', 'corrupt', 'disk', 'install', 'noUpdate', 'jobsRunning'];

/** Update commands reject with plain string codes; anything else becomes "unknown". */
export function updateErrorCode(e: unknown): string {
  const raw = typeof e === 'string' ? e : e && typeof e === 'object' && 'kind' in e ? String((e as { kind: unknown }).kind) : '';
  return KNOWN_ERRORS.includes(raw) ? raw : 'unknown';
}

/** Turns release notes into a short bullet list (markdown "- item" lines or plain lines). */
export function notesToItems(notes: string | null | undefined, max = 6): string[] {
  if (!notes) return [];
  return notes
    .split(/\r?\n/)
    .map((l) => l.replace(/^\s*(?:[-*•]|\d+[.)])\s+/, '').replace(/^#+\s*/, '').trim())
    .filter((l) => l.length > 0)
    .slice(0, max);
}

/** Whether restarting the app now would lose something of the user's. */
export function holds(s: { view: View; modal: boolean; running: number }): boolean {
  return s.modal || s.running > 0 || (s.view !== 'home' && s.view !== 'settings');
}

class UpdatesStore {
  info = $state<UpdateInfo | null>(null);
  state = $state<UpdateState>({ s: 'idle' });
  #noticed = new Set<string>();
  #started = false;

  get busy() {
    return this.state.s === 'checking' || this.state.s === 'downloading' || this.state.s === 'installing';
  }

  async start() {
    if (this.#started) return;
    this.#started = true;
    this.info = await api.updateInfo().catch(() => null);
    await api.listen('app://update-progress', (p) => this.#onProgress(p));
    await api.listen('app://update-available', (ev) => {
      if (this.#noticed.has(ev.version)) return;
      this.#noticed.add(ev.version);
      if (this.state.s === 'idle' || this.state.s === 'upToDate' || (this.state.s === 'error' && this.state.during === 'check'))
        this.state = { s: 'available', m: { version: ev.version, notes: ev.notes, date: ev.date } };
      toasts.show({
        tone: 'info',
        message: t('updates.notice', { version: ev.version }),
        detail: ev.text,
        timeout: 12000,
        action: ev.auto
          ? { label: t('updates.installNow'), run: () => (ui.showSettings('updates'), void this.install()) }
          : { label: t('updates.view'), run: () => ui.showSettings('updates') },
      });
    });
    // The engine only installs by itself after minutes without anyone at the PC: every few seconds is plenty.
    let held: boolean | null = null;
    const tell = () => {
      const now = holds({ view: ui.view, modal: ui.modal, running: api.running() });
      if (now === held) return;
      held = now;
      api.updateHold(now).catch(() => (held = null));
    };
    tell();
    setInterval(tell, 10_000);
  }

  async check() {
    if (this.busy) return;
    this.state = { s: 'checking' };
    try {
      const m = await api.updateCheck();
      this.state = m ? { s: 'available', m } : { s: 'upToDate' };
    } catch (e) {
      this.state = { s: 'error', code: updateErrorCode(e), during: 'check' };
    }
  }

  async install() {
    const cur = this.state;
    if (cur.s !== 'available' && !(cur.s === 'error' && cur.m)) return;
    const m = cur.m!;
    this.state = { s: 'downloading', m, done: 0, total: null };
    try {
      await api.updateInstall();
      // never returns on success (the app restarts)
    } catch (e) {
      this.state = { s: 'error', code: updateErrorCode(e), during: 'install', m };
    }
  }

  #onProgress(p: UpdateProgress) {
    const cur = this.state;
    const m = cur.s === 'downloading' || cur.s === 'installing' || cur.s === 'available' ? cur.m : { version: '', notes: null, date: null };
    if (p.kind === 'downloading') this.state = { s: 'downloading', m, done: p.done, total: p.total };
    else this.state = { s: 'installing', m };
  }
}

export const updates = new UpdatesStore();
