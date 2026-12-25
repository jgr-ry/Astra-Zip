// Real backend: Tauri `invoke` / `listen`.
import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';
import { open as dialogOpen, save as dialogSave } from '@tauri-apps/plugin-dialog';
import { startDrag as pluginStartDrag } from '@crabnebula/tauri-plugin-drag';
import {
  toAzError,
  type Backend,
  type EventMap,
  type EventName,
  type PickOptions,
} from './types';

/** API.md names commands in camelCase; the Rust side registers them in snake_case. Arguments stay camelCase. */
export function commandName(cmd: string): string {
  return cmd.replace(/[A-Z]/g, (c) => '_' + c.toLowerCase());
}

/** Commands still running (an archive being read, a check…): the app must not restart under them. */
let running = 0;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  running++;
  try {
    return await invoke<T>(commandName(cmd), args);
  } catch (e) {
    throw toAzError(e);
  } finally {
    running--;
  }
}

export function createTauriBackend(): Backend {
  const win = getCurrentWindow();
  let savedSize: { w: number; h: number } | null = null;

  return {
    isMock: false,
    windowLabel: win.label,

    openArchive: (path, password) => call('openArchive', { path, password: password ?? null }),
    closeArchive: (id) => call('closeArchive', { id }),
    setPassword: (id, password) => call('setPassword', { id, password }),
    reloadArchive: (id) => call('reloadArchive', { id }),
    extract: (id, options, deleteAfter) => call('extract', { id, options, deleteAfter: deleteAfter ?? false }),
    extractFiles: (paths, dest, smart, folder = false, saveSpace = false) => call('extractFiles', { paths, dest, smart, folder, saveSpace }),
    spaceCheck: (id, options) => call('spaceCheck', { id, options }),
    spaceCheckFile: (path, dest, smart, folder = false) => call('spaceCheckFile', { path, dest, smart, folder }),
    pendingJobs: () => call('pendingJobs'),
    resumeJob: (id, password) => call('resumeJob', { id, password: password ?? null }),
    discardJob: (id, password) => call('discardJob', { id, password: password ?? null }),
    folderDestination: (path) => call('folderDestination', { path }),
    scanArchive: (id) => call('scanArchive', { id }),
    findInArchives: (root, pattern, recursive) => call('findInArchives', { root, pattern, recursive }),
    extractToTemp: (id, paths) => call('extractToTemp', { id, paths }),
    writeTextFile: (path, contents) => call('writeTextFile', { path, contents }),
    savedPasswords: () => call('savedPasswords'),
    setSavedPasswords: (passwords) => call('setSavedPasswords', { passwords }),
    trySavedPasswords: (id) => call('trySavedPasswords', { id }),
    async startDrag(paths, _icon) {
      try {
        // The plugin wants the preview as an image file on disk; the shell provides one.
        const icon = await call<string>('dragIcon');
        await pluginStartDrag({ item: paths, icon, mode: 'copy' });
      } catch (e) {
        throw toAzError(e);
      }
    },
    dragOut: (id, paths) => call('dragOut', { id, paths }),
    smartDestination: (id, parent) => call('smartDestination', { id, parent }),
    testArchive: (id) => call('testArchive', { id }),
    createArchive: (options) => call('createArchive', { options }),
    suggestOutput: (sources, format) => call('suggestOutput', { sources, format }),
    editArchive: (id, ops, password) => call('editArchive', { id, ops, password: password ?? null }),
    convertArchive: (id, options) => call('convertArchive', { id, options }),
    repairArchive: (path, output, keepDamaged) =>
      call('repairArchive', { path, output: output ?? null, keepDamaged }),
    previewEntry: (id, index) => call('previewEntry', { id, index }),
    openEntry: (id, index) => call('openEntry', { id, index }),
    hashFiles: (paths) => call('hashFiles', { paths }),
    benchmark: (seconds) => call('benchmark', { seconds: seconds ?? null }),
    splitFile: (path, size) => call('splitFile', { path, size }),
    joinFiles: (path) => call('joinFiles', { path }),
    cancelJob: (jobId) => call('cancelJob', { jobId }),
    answerConflict: (jobId, choice, applyToAll) => call('answerConflict', { jobId, choice, applyToAll }),
    getSettings: () => call('getSettings'),
    setSettings: (settings) => call('setSettings', { settings }),
    startupRequest: () => call('startupRequest'),
    recentArchives: () => call('recentArchives'),
    clearRecent: () => call('clearRecent'),
    revealPath: (path) => call('revealPath', { path }),
    openPath: (path) => call('openPath', { path }),
    showFolder: (path) => call('showFolder', { path }),
    shellIntegration: () => call('shellIntegration'),
    setShellIntegration: (contextMenu, associations) =>
      call('setShellIntegration', { contextMenu, associations }),
    makeDefaultApp: () => call('makeDefaultApp'),
    systemInfo: () => call('systemInfo'),
    pathInfo: (paths) => call('pathInfo', { paths }),
    languages: () => call('languages'),
    // update commands reject with plain string codes: keep them as-is (not AzError)
    updateInfo: () => invoke('update_info'),
    updateCheck: () => invoke('update_check'),
    updateInstall: () => invoke('update_install'),
    updateHold: (hold) => invoke('update_hold', { hold }),
    running: () => running,
    whatsNew: () => call('whatsNew'),
    whatsNewSeen: () => call('whatsNewSeen'),

    async listen<E extends EventName>(event: E, handler: (payload: EventMap[E]) => void) {
      return tauriListen<EventMap[E]>(event, (e) => handler(e.payload));
    },

    async pickOpen(o: PickOptions) {
      const r = await dialogOpen({
        title: o.title,
        multiple: o.multiple ?? false,
        directory: o.directory ?? false,
        filters: o.filters,
        defaultPath: o.defaultPath,
      });
      if (r === null) return null;
      return Array.isArray(r) ? r : [r];
    },

    async pickSave(o: PickOptions) {
      return dialogSave({ title: o.title, filters: o.filters, defaultPath: o.defaultPath });
    },

    window: {
      minimize: () => win.minimize(),
      toggleMaximize: () => win.toggleMaximize(),
      close: () => win.close(),
      isMaximized: () => win.isMaximized(),
      onResized: (h) => win.onResized(() => h()),
      async setCompact(compact) {
        try {
          // The small Explorer-job windows are created small; "not compact" means
          // they must show something bigger (a result list, an error).
          if (win.label.startsWith('mini-')) {
            if (!compact) {
              await win.setResizable(true);
              await win.setSize(new LogicalSize(760, 560));
              await win.center();
            }
            return;
          }
          if (compact) {
            const size = await win.innerSize();
            const scale = await win.scaleFactor();
            savedSize = { w: size.width / scale, h: size.height / scale };
            await win.setSize(new LogicalSize(440, 210));
            await win.center();
          } else if (savedSize) {
            await win.setSize(new LogicalSize(savedSize.w, savedSize.h));
            await win.center();
          }
        } catch {
          /* window permission not granted: keep the full window */
        }
      },
      async fitStandalone(tall) {
        try {
          await win.setSize(new LogicalSize(tall ? 480 : 440, tall ? 450 : 210));
        } catch {
          /* keep the size */
        }
      },
      async setTheme(theme) {
        try {
          await win.setTheme(theme);
        } catch {
          /* older shells: ignore */
        }
      },
    },
  };
}
