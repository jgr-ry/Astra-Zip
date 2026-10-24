// Top-level view state: which screen, sheets, dialogs and overlays are showing.
import type { PathInfo, Format, BatchItem, ScanReport } from '../api';
import { jobs } from './jobs.svelte';

export type ToolId = 'find' | 'repair' | 'convert' | 'test' | 'checksums' | 'split' | 'benchmark';
export type SettingsPane = 'general' | 'compression' | 'extraction' | 'passwords' | 'integration' | 'updates' | 'advanced' | 'about';
export type View = 'home' | 'browser' | 'tool' | 'settings' | 'standalone';

export interface ExtractSheetState {
  type: 'extract';
  /** pre-selected archive paths; [] = everything */
  selection: string[];
  /** default "what": all or selection */
  whatSelection: boolean;
}
export interface CompressSheetState {
  type: 'compress';
  sources: PathInfo[];
  /** output path forced by the shell ("compressTo") */
  output?: string;
  format?: Format;
}
export interface BatchSheetState {
  type: 'batch';
  paths: string[];
}
export interface BatchResultSheetState {
  type: 'batchResult';
  items: BatchItem[];
  /** how the batch ran, to run one archive again (saving space) */
  retry?: { dest: string | null; smart: boolean; folder: boolean };
}
export interface ScanSheetState {
  type: 'scan';
  name: string;
  report: ScanReport;
}
export type Sheet = ExtractSheetState | CompressSheetState | BatchSheetState | BatchResultSheetState | ScanSheetState;

export interface ConfirmState {
  title: string;
  text?: string;
  confirmLabel: string;
  danger?: boolean;
  /** optional list of items shown in the dialog (e.g. files to add) */
  items?: PathInfo[];
  resolve: (ok: boolean) => void;
}

export interface PasswordState {
  name: string;
  /** Tries a password. Throw an AzError with kind wrongPassword to shake and stay open. */
  attempt: (pw: string) => Promise<void>;
  resolve: (ok: boolean) => void;
}

class UiStore {
  view = $state<View>('home');
  tool = $state<ToolId>('checksums');
  settingsPane = $state<SettingsPane>('general');
  /** where to go back from settings */
  #beforeSettings: View = 'home';

  sheet = $state<Sheet | null>(null);
  confirmDialog = $state<ConfirmState | null>(null);
  passwordDialog = $state<PasswordState | null>(null);
  /** archive path shown in Quick Look, null when closed */
  quickLook = $state<string | null>(null);
  inspector = $state(false);
  sidebar = $state(true);
  /** OS drag over the window (files) */
  dragging = $state(false);
  /** first-run setup overlay */
  setup = $state(false);
  /** what's new sheet content */
  whatsNew = $state<{ version: string; items: string[] } | null>(null);
  /** a demo state requested through the URL (mock only) */
  demo = $state<string | null>(null);

  showTool(t: ToolId) {
    this.tool = t;
    this.view = 'tool';
    this.sheet = null;
  }

  showSettings(pane?: SettingsPane) {
    if (this.view !== 'settings') this.#beforeSettings = this.view === 'standalone' ? 'home' : this.view;
    if (pane) this.settingsPane = pane;
    this.view = 'settings';
    this.sheet = null;
  }

  leaveSettings() {
    this.view = this.#beforeSettings;
  }

  confirm(opts: Omit<ConfirmState, 'resolve'>): Promise<boolean> {
    // A question still open is answered "no" rather than left waiting forever.
    this.confirmDialog?.resolve(false);
    return new Promise((resolve) => {
      this.confirmDialog = {
        ...opts,
        resolve: (ok) => {
          this.confirmDialog = null;
          resolve(ok);
        },
      };
    });
  }

  askPassword(name: string, attempt: (pw: string) => Promise<void>): Promise<boolean> {
    this.passwordDialog?.resolve(false);
    return new Promise((resolve) => {
      this.passwordDialog = {
        name,
        attempt,
        resolve: (ok) => {
          this.passwordDialog = null;
          resolve(ok);
        },
      };
    });
  }

  /** A ZIP to load in the Repair tool when it opens (handed over from Home or the browser). */
  repairPath = $state<string | null>(null);

  /** Opens the Repair tool with an archive already chosen. */
  repair(path: string) {
    this.repairPath = path;
    this.showTool('repair');
    // Already open: it hears this; opening now: it reads repairPath on mount.
    queueMicrotask(() => window.dispatchEvent(new CustomEvent('astra:repair-path', { detail: path })));
  }

  /** Is any modal surface open (keyboard shortcuts of the browser are suspended)? */
  get modal() {
    return !!(this.sheet || this.confirmDialog || this.passwordDialog || this.quickLook || this.setup || this.whatsNew || jobs.pendingConflict);
  }
}

export const ui = new UiStore();
