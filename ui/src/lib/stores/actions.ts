// User-level operations that combine the API, jobs, dialogs and toasts.
import {
  api,
  toAzError,
  type AzError,
  type BatchItem,
  type ScanReport,
  type CreateOptions,
  type CreateReport,
  type EditOp,
  type ExtractOptions,
  type ExtractReport,
  type OpenedArchive,
  type PathInfo,
  type RecentArchive,
  type StartupRequest,
  type TestReport,
} from '../api';
import { archive } from './archive.svelte';
import { jobs, type JobKind } from './jobs.svelte';
import { settings } from './settings.svelte';
import { toasts } from './toasts.svelte';
import { ui } from './ui.svelte';
import { pending } from './pending.svelte';
import { recents } from './recents.svelte';
import { i18n, t } from '../i18n/index.svelte';
import { hostBasename, hostDirname, joinPath, minimalSelection, stripArchiveExt, type Node } from '../util/tree';
import { buildReport, reportFormatFromPath } from '../util/report';
import { archiveIconId } from '../icons/archiveIcons';
import { ARCHIVE_EXTENSIONS } from '../util/filetypes';

export const ARCHIVE_FILTER = () => [
  { name: t('dialogs.archives'), extensions: ARCHIVE_EXTENSIONS },
  { name: t('dialogs.allFiles'), extensions: ['*'] },
];

const archiveName = () => (archive.opened ? hostBasename(archive.opened.info.path) : '');

export function errorMessage(e: AzError): string {
  return t(`errors.${e.kind}` as 'errors.other');
}

/** Shows a failed job / command as a toast, unless it was cancelled. */
export function reportError(e: unknown, title?: string) {
  const err = toAzError(e);
  if (err.kind === 'cancelled') {
    toasts.info(t('toast.cancelled'));
    return;
  }
  // Kept to be continued: say so, and list it with the interrupted jobs.
  if (err.kind === 'paused' || err.kind === 'diskFull') {
    void pending.refresh();
    const action = { label: t('pending.resume'), run: () => void pending.resumeLatest() };
    if (err.kind === 'paused') toasts.show({ message: t('toast.paused'), tone: 'info', action });
    else toasts.error(errorMessage(err), t('toast.diskFull'), action);
    return;
  }
  if (err.kind === 'noSpace' && err.needed !== undefined && err.free !== undefined) {
    toasts.error(title ?? errorMessage(err), t('extract.noSpaceText', { needed: i18n.size(err.needed), free: i18n.size(err.free) }));
    return;
  }
  toasts.error(title ?? errorMessage(err), err.message);
}

/**
 * Runs an extraction. When the destination's disk is too small but the
 * archive can be used up as it is extracted, offers that and runs again.
 */
export async function runExtract(id: number, options: ExtractOptions, name: string, deleteAfter = false): Promise<ExtractReport> {
  const go = (o: ExtractOptions) => jobs.run<ExtractReport>(() => api.extract(id, o, deleteAfter && !o.saveSpace), 'extract', name, { pausable: !!o.saveSpace });
  try {
    return await go(options);
  } catch (e) {
    const err = toAzError(e);
    if (err.kind !== 'noSpace' || options.saveSpace) throw err;
    const check = await api.spaceCheck(id, options).catch(() => null);
    if (!check?.saveSpace) throw err;
    const ok = await ui.confirm({
      title: t('extract.noSpaceTitle', { name }),
      text: `${t('extract.noSpaceText', { needed: i18n.size(check.needed), free: i18n.size(check.free ?? 0) })} ${t('extract.noSpaceOffer', { peak: i18n.size(check.saveSpace.peak) })}`,
      confirmLabel: t('extract.noSpaceConfirm'),
    });
    if (!ok) throw { kind: 'cancelled', message: '' } satisfies AzError;
    return await go({ ...options, saveSpace: true });
  }
}

/** Files that could not be extracted (damaged, links…): the job itself doesn't fail for them. */
function warnMissing(report: ExtractReport | null): boolean {
  if (!report?.warnings?.length) return false;
  toasts.error(t('pending.warnings', { count: report.warnings.length }), report.warnings.slice(0, 3).join('\n'));
  return true;
}

// ───────── opening ─────────

export async function openArchive(path: string): Promise<boolean> {
  const name = hostBasename(path);
  archive.loading = name;
  archive.error = null;
  ui.view = 'browser';
  try {
    let opened: OpenedArchive;
    let typed: string | null = null;
    try {
      opened = await api.openArchive(path);
    } catch (e) {
      const err = toAzError(e);
      if (err.kind !== 'passwordRequired') throw err;
      let result: OpenedArchive | null = null;
      const ok = await ui.askPassword(name, async (pw) => {
        result = await api.openArchive(path, pw);
        typed = pw;
      });
      if (!ok || !result) {
        archive.loading = null;
        if (!archive.opened) ui.view = 'home';
        return false;
      }
      opened = result;
    }
    if (archive.opened && archive.opened.id !== opened.id) void api.closeArchive(archive.opened.id).catch(() => {});
    // The engine keeps each archive's password; a password typed for the
    // previous archive must not follow us into this one.
    archive.password = typed;
    archive.setOpened(opened, settings.value.showHidden);
    archive.loading = null;
    void recents.refresh();
    return true;
  } catch (e) {
    archive.loading = null;
    archive.error = { path, error: toAzError(e) };
    if (!archive.opened) ui.view = 'home';
    return false;
  }
}

export async function pickAndOpen() {
  const r = await api.pickOpen({ title: t('dialogs.openArchive'), filters: ARCHIVE_FILTER() });
  if (r?.[0]) await openArchive(r[0]);
}

export async function closeArchive() {
  if (archive.parents.length) {
    closeNested();
    return;
  }
  const a = archive.opened;
  archive.clear();
  ui.inspector = false;
  ui.view = 'home';
  if (a) await api.closeArchive(a.id).catch(() => {});
}

export async function openRecent(r: RecentArchive) {
  await openArchive(r.path);
}

/** Make sure encrypted content can be read: asks for the password once. */
async function ensurePassword(): Promise<boolean> {
  const a = archive.opened;
  if (!a) return false;
  // saved passwords first: continue silently when one of them works
  const viaSaved = await api.trySavedPasswords(a.id).catch(() => null);
  if (viaSaved) {
    if (archive.opened?.id === a.id) archive.setOpened(viaSaved, settings.value.showHidden, true);
    return true;
  }
  return ui.askPassword(hostBasename(a.info.path), async (pw) => {
    const refreshed = await api.setPassword(a.id, pw);
    // Another archive may have been opened meanwhile: only update this one.
    if (archive.opened?.id !== a.id) return;
    archive.password = pw;
    archive.setOpened(refreshed, settings.value.showHidden, true);
  });
}

/** Runs `fn`; if it fails with passwordRequired, asks for the password and retries once. */
async function withPassword<T>(fn: () => Promise<T>): Promise<T> {
  try {
    return await fn();
  } catch (e) {
    const err = toAzError(e);
    if (err.kind !== 'passwordRequired' && err.kind !== 'wrongPassword') throw err;
    if (!(await ensurePassword())) throw { kind: 'cancelled', message: '' } satisfies AzError;
    return fn();
  }
}

// ───────── destinations ─────────

export function destinations() {
  // An archive opened from inside another is a temp copy: "next to it" means
  // next to the outermost archive, the one on the user's disk.
  const a = archive.parents[0]?.opened ?? archive.opened;
  const next = a ? hostDirname(a.info.path) : null;
  const s = settings.sys;
  return {
    next,
    desktop: s.desktop ?? (s.home ? `${s.home}${s.home.includes('\\') ? '\\' : '/'}Desktop` : null),
    downloads: s.downloads ?? (s.home ? `${s.home}${s.home.includes('\\') ? '\\' : '/'}Downloads` : null),
  };
}

/** Fallback destination when nothing else is known. */
export function defaultDest(): string {
  const d = destinations();
  return d.next ?? d.downloads ?? d.desktop ?? settings.sys.home ?? '.';
}

// ───────── extracting ─────────

export interface ExtractRequest {
  dest: string;
  createFolder: boolean;
  selection: string[];
  flatten: boolean;
  overwrite: ExtractOptions['overwrite'];
  openAfter: boolean;
  /** delete the archive (and volumes) after a clean extraction of everything */
  deleteAfter?: boolean;
  /** use the archive up while extracting (it is gone at the end) */
  saveSpace?: boolean;
  /** saving space: check every file before giving any of the archive back */
  verifyFirst?: boolean;
}

export async function extract(req: ExtractRequest): Promise<ExtractReport | null> {
  const a = archive.opened;
  if (!a) return null;
  const name = archiveName();
  try {
    const dest = req.createFolder ? await api.smartDestination(a.id, req.dest) : req.dest;
    const selection = minimalSelection(req.selection);
    // when extracting a selection from inside a folder, keep paths relative to that folder
    // (not for search hits from elsewhere in the archive: they'd be left out)
    const inFolder = (p: string) => p === archive.folder || p.startsWith(archive.folder + '/');
    const base = selection.length && archive.folder && selection.every(inFolder) ? archive.folder : null;
    const options: ExtractOptions = {
      dest,
      selection,
      base,
      flatten: req.flatten,
      overwrite: req.overwrite,
      keepBroken: false,
      threads: settings.value.threads,
      saveSpace: !!req.saveSpace && selection.length === 0 && !archive.parents.length,
      verifyFirst: !!req.verifyFirst,
    };
    const deleteAfter = !!req.deleteAfter && selection.length === 0 && !archive.parents.length;
    const report = await withPassword(() => runExtract(a.id, options, name, deleteAfter));
    const target = report?.dest ?? dest;
    const incomplete = warnMissing(report) || !!report?.skipped;
    if (report?.archiveRemoved) {
      if (archive.opened?.id === a.id) {
        archive.clear();
        ui.inspector = false;
        ui.view = 'home';
      }
      void recents.refresh();
      toasts.success(t('extract.savedToast', { name, size: i18n.size(report.freedBytes ?? 0) }), {
        label: t('common.showInFolder'),
        run: () => void api.revealPath(target),
      });
    } else if (deleteAfter && !incomplete) {
      // the engine deleted and closed the archive (clear it only if it is still the one shown)
      if (archive.opened?.id === a.id) {
        archive.clear();
        ui.inspector = false;
        ui.view = 'home';
      }
      void recents.refresh();
      toasts.success(t('extract.deletedToast', { name }), { label: t('common.showInFolder'), run: () => void api.revealPath(target) });
    } else {
      toasts.success(t('toast.extracted', { time: i18n.duration(lastElapsed(report)) }), {
        label: t('common.showInFolder'),
        run: () => void api.revealPath(target),
      });
    }
    if (req.openAfter) void api.showFolder(target);
    return report;
  } catch (e) {
    reportError(e, t('toast.failed'));
    return null;
  }
}

/** Elapsed time of the last finished job (the reports don't all carry it). */
function lastElapsed(report: unknown): number {
  const r = report as { elapsedMs?: number } | null;
  return r?.elapsedMs ?? jobs.lastElapsedMs;
}

/** "Extraer aquí": next to the archive, smart folder, settings' overwrite. */
export async function extractHere(selection: string[]) {
  return extract({
    dest: defaultDest(),
    createFolder: true,
    selection,
    flatten: false,
    overwrite: settings.value.overwrite,
    openAfter: settings.value.afterExtract === 'openFolder',
  });
}

export async function extractToPicked(selection: string[]) {
  const dir = await api.pickOpen({ title: t('dialogs.chooseDest'), directory: true, defaultPath: defaultDest() });
  if (!dir?.[0]) return;
  return extract({
    dest: dir[0],
    createFolder: false,
    selection,
    flatten: false,
    overwrite: settings.value.overwrite,
    openAfter: settings.value.afterExtract === 'openFolder',
  });
}

// ───────── compressing ─────────

export async function compress(options: CreateOptions): Promise<CreateReport | null> {
  const name = hostBasename(options.output);
  try {
    const report = await jobs.run<CreateReport>(() => api.createArchive(options), 'compress', name, { pausable: !!options.moveFiles });
    const saved = report.inputBytes > 0 ? 1 - report.outputBytes / report.inputBytes : 0;
    if (report.warnings?.length) toasts.error(t('pending.warnings', { count: report.warnings.length }), report.warnings.slice(0, 3).join('\n'));
    toasts.success(
      report.movedFiles
        ? t('compress.movedToast', { name: hostBasename(report.output), count: report.movedFiles })
        : saved > 0.02
        ? t('toast.createdSaved', { name: hostBasename(report.output), percent: i18n.percent(saved) })
        : t('toast.created', { name: hostBasename(report.output), time: i18n.duration(report.elapsedMs) }),
      { label: t('common.showInFolder'), run: () => void api.revealPath(report.output) },
    );
    void recents.refresh();
    return report;
  } catch (e) {
    reportError(e, t('toast.failed'));
    return null;
  }
}

export async function pickSourcesAndCompress() {
  const r = await api.pickOpen({ title: t('dialogs.chooseFiles'), multiple: true });
  if (!r?.length) return;
  await startCompress(r);
}

export async function startCompress(paths: string[], output?: string) {
  const info = await api.pathInfo(paths).catch(() =>
    paths.map((p) => ({ path: p, name: hostBasename(p), isDir: false, size: 0, isArchive: false })),
  );
  ui.sheet = { type: 'compress', sources: info, output };
}

// ───────── editing ─────────

async function edit(ops: EditOp[], kind: JobKind = 'edit'): Promise<boolean> {
  const a = archive.opened;
  if (!a || !a.canEdit) return false;
  try {
    // The engine knows this archive's password; sending ours could be another archive's.
    const result = await jobs.run<OpenedArchive>(() => api.editArchive(a.id, ops), kind, archiveName());
    // Another archive may have been opened while this one was being edited.
    if (archive.opened?.id !== a.id) return true;
    if (result && typeof result === 'object' && 'entries' in result) archive.setOpened(result, settings.value.showHidden, true);
    else archive.setOpened(await api.reloadArchive(a.id), settings.value.showHidden, true);
    return true;
  } catch (e) {
    reportError(e, t('toast.failed'));
    return false;
  }
}

export async function deletePaths(paths: string[]) {
  if (!paths.length || !archive.canEdit) return;
  if (settings.value.confirmDelete) {
    const ok = await ui.confirm({
      title: t('browser.deleteTitle', { count: paths.length, name: paths[0].split('/').pop() ?? '' }),
      text: t('browser.deleteText'),
      confirmLabel: t('browser.deleteConfirm'),
      danger: true,
    });
    if (!ok) return;
  }
  if (await edit([{ op: 'delete', paths: minimalSelection(paths) }])) archive.clearSelection();
}

export async function renamePath(from: string, newName: string) {
  const parent = from.includes('/') ? from.slice(0, from.lastIndexOf('/')) : '';
  const to = joinPath(parent, newName.trim());
  if (to === from) return;
  if (await edit([{ op: 'rename', from, to }])) {
    archive.selection = new Set([to]);
    archive.focusPath = to;
  }
}

export async function newFolder(name: string) {
  const path = joinPath(archive.folder, name);
  if (await edit([{ op: 'newFolder', path }])) {
    archive.selection = new Set([path]);
    archive.focusPath = path;
    archive.renaming = path;
  }
}

export async function setComment(text: string) {
  if (await edit([{ op: 'comment', text }])) toasts.success(t('inspector.commentSaved'));
}

/** Add files to the current folder, after a confirmation sheet. */
export async function addToArchive(paths: string[]) {
  const a = archive.opened;
  if (!a || !paths.length) return;
  if (!a.canEdit) {
    toasts.info(t('browser.readOnly', { format: a.info.format.toUpperCase() }));
    return;
  }
  const info: PathInfo[] = await api
    .pathInfo(paths)
    .catch(() => paths.map((p) => ({ path: p, name: hostBasename(p), isDir: false, size: 0, isArchive: false })));
  const folderName = archive.folder ? archive.folder.split('/').pop()! : archiveName();
  const ok = await ui.confirm({
    title: t('browser.addTitle', { count: info.length, name: info[0]?.name ?? '', folder: folderName }),
    text: t('browser.addText'),
    confirmLabel: t('browser.addConfirm'),
    items: info,
  });
  if (!ok) return;
  await edit([{ op: 'add', sources: paths, into: archive.folder }]);
}

export async function pickAndAdd() {
  const r = await api.pickOpen({ title: t('dialogs.chooseFiles'), multiple: true });
  if (r?.length) await addToArchive(r);
}

// ───────── test / entries ─────────

export async function testCurrent() {
  const a = archive.opened;
  if (!a) return;
  try {
    const r = await withPassword(() => jobs.run<TestReport>(() => api.testArchive(a.id), 'test', archiveName()));
    if (r.failed.length) toasts.error(t('toast.testedFailed', { count: r.failed.length }), r.failed.map((f) => f.path).join('\n'));
    else toasts.success(t('toast.tested', { count: i18n.num(r.ok) }));
  } catch (e) {
    reportError(e, t('toast.failed'));
  }
}

export async function openEntry(index: number) {
  const a = archive.opened;
  if (!a) return;
  try {
    await withPassword(() => api.openEntry(a.id, index));
  } catch (e) {
    reportError(e);
  }
}

export async function unlockForPreview(): Promise<boolean> {
  return ensurePassword();
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // fallback for webviews without clipboard permission
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    ta.remove();
    return ok;
  }
}

// ───────── drops & startup ─────────

/** Files dropped onto the window. */
export async function handleDrop(paths: string[]) {
  if (!paths.length || ui.view === 'standalone') return;
  // A dialog or sheet is waiting for an answer: don't open something behind it.
  if (ui.modal) {
    toasts.info(t('browser.dropBusy'));
    return;
  }
  if (ui.view === 'tool' && ui.tool === 'checksums') {
    window.dispatchEvent(new CustomEvent('astra:checksums-drop', { detail: paths }));
    return;
  }
  if (ui.view === 'browser' && archive.opened) {
    await addToArchive(paths);
    return;
  }
  const info = await api.pathInfo(paths).catch(() => [] as PathInfo[]);
  if (info.length === 1 && info[0].isArchive) {
    await openArchive(info[0].path);
    return;
  }
  if (info.length > 1 && info.every((i) => i.isArchive)) {
    offerBatch(info.map((i) => i.path));
    return;
  }
  ui.sheet = { type: 'compress', sources: info.length ? info : paths.map((p) => ({ path: p, name: hostBasename(p), isDir: false, size: 0, isArchive: false })) };
}

/** Acts on a StartupRequest (from startupRequest() or app://open). */
export async function handleStartup(req: StartupRequest) {
  const first = req.paths[0];
  switch (req.action) {
    case 'none':
      return;
    case 'open':
      if (first) await openArchive(first);
      return;
    case 'compress':
      if (req.paths.length) await startCompress(req.paths);
      return;
    case 'compressTo': {
      if (!req.paths.length) return;
      if (req.standalone) {
        await standaloneCompress(req.paths);
        return;
      }
      await startCompress(req.paths);
      return;
    }
    case 'extractTo':
      if (!first) return;
      // Several archives: one batch, asking where to put them all.
      if (req.paths.length > 1) {
        offerBatch(req.paths);
        return;
      }
      if (await openArchive(first)) ui.sheet = { type: 'extract', selection: [], whatSelection: false };
      return;
    case 'extractHere':
    case 'extractSmart':
    case 'extractFolder': {
      if (!first) return;
      const mode = req.action === 'extractSmart' ? 'smart' : req.action === 'extractFolder' ? 'folder' : 'here';
      if (req.paths.length > 1) {
        await batchStartup(req.paths, mode, req.standalone);
        return;
      }
      await standaloneExtract(req.paths, mode, req.standalone);
      return;
    }
  }
}

/** Explorer "Extraer aquí" / "Extraer en carpeta": only the progress HUD, the window closes when done. */
async function standaloneExtract(paths: string[], mode: 'here' | 'smart' | 'folder', standalone: boolean) {
  if (standalone) {
    ui.view = 'standalone';
    void api.window.setCompact(true);
  }
  let allOk = true;
  for (const path of paths) {
    const opened = await (async () => {
      try {
        return await api.openArchive(path);
      } catch (e) {
        const err = toAzError(e);
        if (err.kind !== 'passwordRequired') throw err;
        let r: OpenedArchive | null = null;
        const ok = await ui.askPassword(hostBasename(path), async (pw) => {
          r = await api.openArchive(path, pw);
        });
        return ok ? r : null;
      }
    })().catch((e) => {
      allOk = false;
      reportError(e, t('errors.openFailed', { name: hostBasename(path) }));
      return null;
    });
    if (!opened) {
      allOk = false;
      continue;
    }
    const parent = hostDirname(path);
    try {
      const dest = mode === 'smart' ? await api.smartDestination(opened.id, parent) : mode === 'folder' ? await api.folderDestination(path) : parent;
      const run = () =>
        runExtract(
          opened.id,
          {
            dest,
            selection: [],
            base: null,
            flatten: false,
            overwrite: settings.value.overwrite,
            keepBroken: false,
            threads: settings.value.threads,
          },
          hostBasename(path),
        );
      let report: ExtractReport;
      try {
        report = await run();
      } catch (e) {
        const err = toAzError(e);
        if (err.kind !== 'passwordRequired' && err.kind !== 'wrongPassword') throw err;
        const ok = await ui.askPassword(hostBasename(path), async (pw) => {
          await api.setPassword(opened.id, pw);
        });
        if (!ok) throw { kind: 'cancelled', message: '' } satisfies AzError;
        report = await run();
      }
      if (warnMissing(report)) allOk = false;
      if (!standalone) {
        toasts.success(t('toast.extracted', { time: i18n.duration(lastElapsed(report)) }), {
          label: t('common.showInFolder'),
          run: () => void api.revealPath(report.dest ?? dest),
        });
      } else if (settings.value.afterExtract === 'openFolder') {
        void api.showFolder(report.dest ?? dest);
      }
    } catch (e) {
      allOk = false;
      reportError(e, t('toast.failed'));
    } finally {
      void api.closeArchive(opened.id).catch(() => {});
    }
  }
  finishStandalone(standalone, allOk);
}

/** Several archives from Explorer: one batch job, each next to itself. */
async function batchStartup(paths: string[], mode: 'here' | 'smart' | 'folder', standalone: boolean) {
  if (standalone) {
    ui.view = 'standalone';
    void api.window.setCompact(true);
  }
  const items = await extractBatch(paths, null, mode === 'smart', { silent: standalone, folder: mode === 'folder' });
  const ok = !!items && items.every((i) => !i.error && !i.warnings?.length);
  if (standalone && !ok && items) {
    void api.window.setCompact(false);
    ui.view = 'home';
    ui.sheet = { type: 'batchResult', items, retry: { dest: null, smart: mode === 'smart', folder: mode === 'folder' } };
    return;
  }
  finishStandalone(standalone, ok);
}

async function standaloneCompress(paths: string[]) {
  ui.view = 'standalone';
  void api.window.setCompact(true);
  const s = settings.value;
  let ok = false;
  try {
    const output = await api.suggestOutput(paths, s.defaultFormat);
    const report = await compress({
      output,
      format: s.defaultFormat,
      sources: paths,
      level: s.defaultLevel,
      zipMethod: s.defaultZipMethod,
      password: null,
      encryptNames: false,
      solid: true,
      threads: s.threads,
      volumeSize: null,
      comment: '',
      exclude: [],
      smartStore: s.smartStore,
      deleteSources: false,
      rootFolder: null,
      overwrite: false,
      sfx: false,
      sfxStub: null,
    });
    ok = !!report;
  } catch (e) {
    reportError(e, t('toast.failed'));
  }
  finishStandalone(true, ok);
}

function finishStandalone(standalone: boolean, ok: boolean) {
  if (!standalone) return;
  if (ok) {
    setTimeout(() => void api.window.close(), 1500);
  } else {
    // keep the window open so the error can be read; switch back to a normal window
    void api.window.setCompact(false);
    ui.view = 'home';
  }
}

// ───────── archives inside archives ─────────

export function isArchiveName(name: string): boolean {
  return archiveIconId(name) !== null && !/\.(z\d{2})$/i.test(name);
}

/** Opens an entry that is itself an archive, keeping the current archive as its parent. */
export async function openNested(node: Node) {
  const a = archive.opened;
  if (!a || node.isDir) return;
  const showHidden = settings.value.showHidden;
  archive.loading = node.name;
  try {
    const [tmp] = await withPassword(() => api.extractToTemp(a.id, [node.path]));
    if (!tmp) throw { kind: 'io', message: node.name } satisfies AzError;
    let child: OpenedArchive;
    try {
      child = await api.openArchive(tmp);
    } catch (e) {
      const err = toAzError(e);
      if (err.kind !== 'passwordRequired') throw err;
      let r: OpenedArchive | null = null;
      const ok = await ui.askPassword(node.name, async (pw) => {
        r = await api.openArchive(tmp, pw);
      });
      if (!ok || !r) return;
      child = r;
    }
    archive.pushNested(child, node.path, showHidden);
    ui.inspector = false;
  } catch (e) {
    reportError(e, t('errors.openFailed', { name: node.name }));
  } finally {
    archive.loading = null;
  }
}

/** Closes the nested archive and returns to its parent. */
export function closeNested() {
  const child = archive.popNested(settings.value.showHidden);
  if (child) void api.closeArchive(child.id).catch(() => {});
}

/** Go back to a given ancestor (index into archive.parents). */
export function backToParent(index: number) {
  while (archive.parents.length > index) closeNested();
}

/** Display names of the chain: ["Proyecto.zip", "drivers.zip"]. */
export function archiveChain(): string[] {
  const out: string[] = [];
  archive.parents.forEach((p, i) => out.push(i === 0 ? hostBasename(p.opened.info.path) : archive.parents[i - 1].childPath.split('/').pop()!));
  if (archive.opened) out.push(archive.parents.length ? archive.parents.at(-1)!.childPath.split('/').pop()! : hostBasename(archive.opened.info.path));
  return out;
}

// ───────── drag out to Explorer ─────────

const DRAG_ICON =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAU0lEQVR4nO3OMQ0AIBDAQPybBgkMlXQ2c3K27+zDrNzMOgIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgP8BWwIBMI7CP2gAAAAASUVORK5CYII=';

/** Drags the selected entries out of the window as real files. */
export async function dragOut(paths: string[]) {
  const a = archive.opened;
  if (!a || !paths.length) return;
  const sel = minimalSelection(paths);
  if (api.isMock) {
    toasts.info(t('browser.dragOutMock', { count: sel.length }));
    return;
  }
  try {
    // Windows: the drag starts now and the files are extracted at the drop.
    await api.dragOut(a.id, sel);
    return;
  } catch (e) {
    const err = toAzError(e);
    if (err.kind === 'passwordRequired') {
      // A drag can't stop to ask: ask now, and the next drag works.
      if (await ensurePassword()) toasts.info(t('browser.dragAgain'));
      return;
    }
    if (err.kind !== 'unsupported') {
      reportError(e);
      return;
    }
  }
  try {
    const files = await withPassword(() => api.extractToTemp(a.id, sel));
    if (files.length) await api.startDrag(files, DRAG_ICON);
  } catch (e) {
    reportError(e);
  }
}

jobs.onBackgroundError = (e) => reportError(e, t('toast.failed'));

// ───────── antivirus ─────────

export async function scanCurrent() {
  const a = archive.opened;
  if (!a) return;
  const name = archiveName();
  try {
    const report = await withPassword(() => jobs.run<ScanReport>(() => api.scanArchive(a.id), 'scan', name));
    ui.sheet = { type: 'scan', name, report };
  } catch (e) {
    reportError(e, t('toast.failed'));
  }
}

// ───────── export list ─────────

export async function exportList() {
  const a = archive.opened;
  if (!a) return;
  const name = archiveName();
  const base = stripArchiveExt(name);
  const dir = hostDirname(a.info.path) || settings.sys.documents || '';
  const sep = dir.includes('\\') ? '\\' : '/';
  const path = await api.pickSave({
    title: t('browser.exportList').replace('…', ''),
    defaultPath: dir ? `${dir}${sep}${base}.html` : `${base}.html`,
    filters: [
      { name: t('export.html'), extensions: ['html'] },
      { name: t('export.csv'), extensions: ['csv'] },
      { name: t('export.txt'), extensions: ['txt'] },
    ],
  });
  if (!path) return;
  const content = buildReport(reportFormatFromPath(path), {
    info: a.info,
    archiveName: name,
    entries: a.entries,
    locale: i18n.locale,
    now: Math.floor(Date.now() / 1000),
    labels: {
      title: t('export.title'),
      generated: t('export.generated'),
      name: t('browser.col.name'),
      path: t('inspector.path'),
      size: t('browser.col.size'),
      packed: t('browser.col.packed'),
      ratio: t('browser.col.ratio'),
      modified: t('browser.col.modified'),
      method: t('browser.col.method'),
      crc: t('inspector.crc'),
      encrypted: t('browser.col.encrypted'),
      yes: t('common.yes'),
      no: t('common.no'),
      files: t('export.files'),
      totals: t('export.totals'),
      savings: t('export.savings'),
      format: t('export.format'),
    },
  });
  try {
    await api.writeTextFile(path, content);
    toasts.success(t('export.saved', { name: hostBasename(path) }), { label: t('common.open'), run: () => void api.openPath(path) });
  } catch (e) {
    reportError(e, t('toast.failed'));
  }
}

// ───────── batch extraction ─────────

export function offerBatch(paths: string[]) {
  ui.sheet = { type: 'batch', paths };
}

export async function extractBatch(
  paths: string[],
  dest: string | null,
  smart: boolean,
  opts: { silent?: boolean; folder?: boolean; saveSpace?: boolean } = {},
): Promise<BatchItem[] | null> {
  try {
    const items = await jobs.run<BatchItem[]>(
      () => api.extractFiles(paths, dest, smart, opts.folder ?? false, opts.saveSpace ?? false),
      'extract',
      paths.length === 1 ? hostBasename(paths[0]) : t('batch.title', { count: paths.length }).replace(/^\S+\s/, ''),
      { pausable: !!opts.saveSpace },
    );
    if (!opts.silent) ui.sheet = { type: 'batchResult', items, retry: { dest, smart, folder: opts.folder ?? false } };
    return items;
  } catch (e) {
    reportError(e, t('toast.failed'));
    return null;
  }
}
