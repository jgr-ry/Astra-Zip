import { api, type Settings, type SystemInfo, type ShellIntegration, type Languages } from '../api';
import { i18n, resolveLocale, NATIVE_NAMES, LOCALES } from '../i18n/index.svelte';

export const DEFAULT_SETTINGS: Settings = {
  theme: 'system',
  language: 'system',
  accent: 'blue',
  defaultFormat: 'zip',
  defaultLevel: 'normal',
  defaultZipMethod: 'deflate',
  threads: 0,
  smartStore: true,
  afterExtract: 'nothing',
  overwrite: 'ask',
  confirmDelete: true,
  showHidden: false,
  checkUpdates: true,
  autoUpdate: true,
  setupDone: false,
};

const media = typeof window !== 'undefined' ? window.matchMedia('(prefers-color-scheme: dark)') : null;

class SettingsStore {
  value = $state<Settings>({ ...DEFAULT_SETTINGS });
  sys = $state<SystemInfo>({
    os: 'windows',
    threads: 8,
    version: '0.2.1',
    mica: false,
    home: null,
    desktop: null,
    downloads: null,
    documents: null,
  });
  shell = $state<ShellIntegration>({ supported: false, contextMenu: false, associations: [], defaults: [] });
  systemDark = $state(media?.matches ?? false);
  loaded = $state(false);
  languages = $state<Languages>({ current: 'es', system: 'es', available: LOCALES.map((c) => [c, NATIVE_NAMES[c]] as [string, string]) });
  /** Theme forced by a demo URL (screenshots); not persisted. */
  forcedTheme = $state<'light' | 'dark' | null>(null);

  get dark() {
    if (this.forcedTheme) return this.forcedTheme === 'dark';
    return this.value.theme === 'dark' || (this.value.theme === 'system' && this.systemDark);
  }

  async load() {
    media?.addEventListener('change', (e) => {
      this.systemDark = e.matches;
      this.apply();
    });
    const [s, sys, shell, langs] = await Promise.all([
      api.getSettings().catch(() => ({ ...DEFAULT_SETTINGS })),
      api.systemInfo().catch(() => this.sys),
      api.shellIntegration().catch(() => this.shell),
      api.languages().catch(() => null),
    ]);
    if (langs) {
      this.languages = langs;
      i18n.system = resolveLocale(langs.system);
    }
    this.value = { ...DEFAULT_SETTINGS, ...s };
    this.sys = sys;
    this.shell = shell;
    this.loaded = true;
    this.apply();
    void api.window.setTheme(this.value.theme === 'system' ? null : this.value.theme);
  }

  /** Applies theme, accent, language and mica to the document. */
  apply() {
    const root = document.documentElement;
    root.dataset.theme = this.dark ? 'dark' : 'light';
    root.dataset.accent = this.value.accent;
    root.dataset.mica = String(this.sys.mica);
    root.dataset.os = this.sys.os;
    i18n.setLanguage(this.value.language);
  }

  async update(patch: Partial<Settings>) {
    const prevTheme = this.value.theme;
    this.value = { ...this.value, ...patch };
    this.apply();
    if (patch.theme && patch.theme !== prevTheme) {
      void api.window.setTheme(patch.theme === 'system' ? null : patch.theme);
    }
    try {
      this.value = { ...DEFAULT_SETTINGS, ...(await api.setSettings($state.snapshot(this.value) as Settings)) };
      this.apply();
    } catch (e) {
      console.error('setSettings failed', e);
    }
  }

  /** Makes Astra Zip the default for archives; true when Windows' Settings was opened to confirm. */
  async makeDefault(): Promise<boolean> {
    try {
      const r = await api.makeDefaultApp();
      this.shell = r.status;
      return r.openedSettings;
    } catch (e) {
      console.error('makeDefaultApp failed', e);
      return false;
    }
  }

  /** Re-reads what Windows opens with Astra Zip (after the user confirms in Settings). */
  async refreshShell() {
    try {
      this.shell = await api.shellIntegration();
    } catch {
      /* keep what we have */
    }
  }

  async updateShell(contextMenu: boolean, associations: ShellIntegration['associations']) {
    this.shell = { ...this.shell, contextMenu, associations };
    try {
      this.shell = await api.setShellIntegration(contextMenu, associations);
    } catch (e) {
      console.error('setShellIntegration failed', e);
    }
  }
}

export const settings = new SettingsStore();
