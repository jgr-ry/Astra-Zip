// A realistic fake backend so the whole UI runs in a plain browser.
import type {
  PendingJob,
  Backend,
  ConflictChoice,
  CreateOptions,
  Entry,
  EventMap,
  EventName,
  ExtractOptions,
  OpenedArchive,
  ProgressSnapshot,
  Settings,
  ShellIntegration,
  StartupRequest,
  AzError,
  Format,
  Preview,
  HashResult,
  BatchItem,
  FindReport,
  ScanReport,
} from './types';
import * as D from './mockdata';
import { LANGUAGE_NAMES, UPDATE_NOTICE, WHATS_NEW_020 } from './mockupdates';
import { hostBasename, hostDirname, hostJoin, normalizePath, stripArchiveExt } from '../util/tree';
import { FORMAT_EXT, isIncompressible } from '../util/filetypes';

type Handler = (p: unknown) => void;

const DEFAULT_SETTINGS: Settings = {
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
  setupDone: true,
};

const SETTINGS_KEY = 'astra-zip.mock.settings';

const err = (kind: AzError['kind'], message: string): AzError => ({ kind, message });
const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

interface MockArchive {
  id: number;
  path: string;
  format: Format;
  entries: Entry[];
  comment: string | null;
  password: string | null;
  needsPassword: boolean;
}

interface Job {
  id: number;
  cancelled: boolean;
  conflictResolve: ((c: ConflictChoice) => void) | null;
  applyAll: ConflictChoice | null;
}

export function createMockBackend(): Backend {
  const handlers = new Map<string, Set<Handler>>();
  const emit = <E extends EventName>(event: E, payload: EventMap[E]) => {
    handlers.get(event)?.forEach((h) => h(payload));
  };

  const archives = new Map<number, MockArchive>();
  const jobs = new Map<number, Job>();
  let nextArchive = 1;
  let nextJob = 1;
  let conflictShown = false;
  let recents = [...D.RECENTS];
  let savedPw: string[] = ['Verano2024!', 'oficina-2026'];
  /** last text written with writeTextFile (the export demo shows it) */
  const written = new Map<string, string>();
  let shell: ShellIntegration = { supported: true, contextMenu: true, associations: ['zip', 'sevenZ', 'rar', 'tarGz'], defaults: ['zip', 'sevenZ', 'tarGz'] };

  const hashDemo = typeof location !== 'undefined' ? new URLSearchParams(location.hash.slice(1)) : new URLSearchParams();
  const startup: StartupRequest = (() => {
    const a = hashDemo.get('startup');
    if (a === 'compress') return { action: 'compress', paths: [`${D.DESKTOP}\\Fotos Lisboa`, `${D.DESKTOP}\\notas.txt`], standalone: false };
    if (a === 'extractSmart') return { action: 'extractSmart', paths: [D.DEMO_ARCHIVE], standalone: true };
    if (a === 'open') return { action: 'open', paths: [D.DEMO_ARCHIVE], standalone: false };
    return { action: 'none', paths: [], standalone: false };
  })();
  let startupConsumed = false;

  // demo knobs for the update flow: #demo=updates-* / &update=uptodate|error|norelease|unsupported
  const demoName = hashDemo.get('demo') ?? '';
  const updateMode =
    hashDemo.get('update') ??
    (demoName === 'updates-uptodate' ? 'uptodate' : demoName === 'updates-error' ? 'error' : demoName === 'updates-norelease' ? 'norelease' : 'available');
  let installing = false;
  // #demo=pending: jobs a power cut left behind
  let pendingList: PendingJob[] =
    demoName === 'pending'
      ? [
          { id: 'a1', created: 1792850000, kind: 'extract', archive: `${D.DOWNLOADS}\\Cyberpunk 2077.part1.rar`, target: 'D:\\Juegos\\Cyberpunk 2077', bytesTotal: 71_400_000_000, bytesDone: 31_900_000_000, filesTotal: 1840, filesDone: 902, consuming: true, moving: false, needsPassword: false },
          { id: 'b2', created: 1792851000, kind: 'create', archive: `${D.DESKTOP}\\Partidas guardadas.zip`, target: `${D.DESKTOP}\\Partidas guardadas`, bytesTotal: 9_800_000_000, bytesDone: 4_100_000_000, filesTotal: 320, filesDone: 141, consuming: false, moving: true, needsPassword: false },
          { id: 'c3', created: 1792852000, kind: 'extract', archive: D.DEMO_ARCHIVE, target: `${D.DOWNLOADS}\\Proyecto Aurora`, bytesTotal: 640_000_000, bytesDone: 220_000_000, filesTotal: 60, filesDone: 21, consuming: false, moving: false, needsPassword: true },
        ]
      : [];
  let whatsNewShown = demoName !== 'whatsnew';

  let settings: Settings = (() => {
    try {
      const raw = localStorage.getItem(SETTINGS_KEY);
      if (raw) return { ...DEFAULT_SETTINGS, ...JSON.parse(raw) };
    } catch {
      /* storage blocked */
    }
    return { ...DEFAULT_SETTINGS };
  })();

  function snapshot(a: MockArchive): OpenedArchive {
    const files = a.entries.filter((e) => !e.isDir);
    const dirSet = new Set<string>();
    for (const e of a.entries) {
      const parts = e.path.split('/');
      const upto = e.isDir ? parts.length : parts.length - 1;
      for (let i = 1; i <= upto; i++) dirSet.add(parts.slice(0, i).join('/'));
    }
    const unknownPacked = files.some((f) => f.packed === null);
    const unpacked = files.reduce((s, f) => s + f.size, 0);
    const packed = files.reduce((s, f) => s + (f.packed ?? 0), 0);
    const methods = [...new Set(files.map((f) => f.method).filter((m): m is string => !!m))];
    const isTar = a.format.startsWith('tar');
    return {
      id: a.id,
      canEdit: a.format === 'zip' || a.format === 'sevenZ' || a.format === 'tar' || isTar,
      entries: a.entries.map((e) => ({ ...e })),
      info: {
        format: a.format,
        path: a.path,
        archiveSize: isTar ? 61_220 : unknownPacked ? Math.round(unpacked * 0.3) : packed + files.length * 92 + 22,
        files: files.length,
        dirs: dirSet.size,
        unpacked,
        packed: unknownPacked ? 61_220 : packed,
        encrypted: files.some((f) => f.encrypted),
        encryptedNames: a.format === 'sevenZ' && a.needsPassword,
        solid: a.format === 'sevenZ' || a.format === 'rar' || isTar,
        volumes: a.format === 'rar' ? 3 : 1,
        comment: a.comment,
        methods: methods.length ? methods : isTar ? ['Zstandard'] : [],
      },
    };
  }

  function get(id: number): MockArchive {
    const a = archives.get(id);
    if (!a) throw err('other', `No hay ningún archivo abierto con id ${id}`);
    return a;
  }

  function touchRecent(path: string, size: number, format: Format) {
    recents = [{ path, openedAt: Math.floor(Date.now() / 1000), size, format }, ...recents.filter((r) => r.path !== path)].slice(0, 12);
  }

  /** Runs a fake job: ~2 s of progress, optional conflict, then done/error. */
  function runJob(opts: {
    files: string[];
    bytes: number;
    phase: string;
    durationMs?: number;
    conflictAt?: { index: number; archivePath: string; dest: string } | null;
    result: () => unknown;
    fail?: AzError;
  }): number {
    const id = nextJob++;
    const job: Job = { id, cancelled: false, conflictResolve: null, applyAll: null };
    jobs.set(id, job);
    const duration = opts.durationMs ?? 2000;
    const tick = 100;
    const steps = Math.max(1, Math.round(duration / tick));
    const filesTotal = Math.max(1, opts.files.length);
    const started = performance.now();
    let pausedMs = 0;

    (async () => {
      await delay(30);
      for (let s = 0; s <= steps; s++) {
        if (job.cancelled) {
          emit('job://error', { jobId: id, error: err('cancelled', 'Operación cancelada') });
          jobs.delete(id);
          return;
        }
        // ease-out progress so the speed readout looks alive
        const t = s / steps;
        const frac = 1 - Math.pow(1 - t, 1.6);
        const filesDone = Math.min(filesTotal, Math.floor(frac * filesTotal));
        if (opts.conflictAt && !conflictShown && filesDone >= opts.conflictAt.index) {
          conflictShown = true;
          const c = opts.conflictAt;
          const pauseStart = performance.now();
          const choice = await new Promise<ConflictChoice>((resolve) => {
            job.conflictResolve = resolve;
            emit('job://conflict', {
              jobId: id,
              conflict: {
                path: hostJoin(c.dest, c.archivePath.replace(/\//g, '\\')),
                archivePath: c.archivePath,
                existingSize: 4_802,
                existingModified: Math.floor(Date.now() / 1000) - 9 * 86400,
                newSize: 4_812,
                newModified: Math.floor(Date.now() / 1000) - 1800,
              },
            });
          });
          pausedMs += performance.now() - pauseStart;
          job.conflictResolve = null;
          if (choice === 'cancel') {
            emit('job://error', { jobId: id, error: err('cancelled', 'Operación cancelada') });
            jobs.delete(id);
            return;
          }
        }
        const elapsedMs = performance.now() - started - pausedMs;
        const bytesDone = Math.round(opts.bytes * frac);
        const progress: ProgressSnapshot = {
          bytesTotal: opts.bytes,
          bytesDone,
          filesTotal,
          filesDone,
          current: opts.files[Math.min(filesTotal - 1, filesDone)] ?? '',
          phase: opts.phase,
          elapsedMs,
          speed: elapsedMs > 0 ? (bytesDone / elapsedMs) * 1000 : 0,
        };
        emit('job://progress', { jobId: id, progress });
        if (s < steps) await delay(tick);
      }
      jobs.delete(id);
      if (opts.fail) emit('job://error', { jobId: id, error: opts.fail });
      else emit('job://done', { jobId: id, result: opts.result() });
    })();
    return id;
  }

  function selectEntries(a: MockArchive, selection: string[]): Entry[] {
    const files = a.entries.filter((e) => !e.isDir);
    if (!selection.length) return files;
    const sel = selection.map(normalizePath);
    return files.filter((e) => sel.some((s) => e.path === s || e.path.startsWith(s + '/')));
  }

  function previewFor(a: MockArchive, e: Entry): Preview {
    const name = e.path.toLowerCase();
    const text = (t: string, mime: string): Preview => ({ kind: 'text', mime, text: t, dataUrl: null, hex: null, size: e.size, truncated: false });
    const img = (url: string, mime: string): Preview => ({ kind: 'image', mime, text: null, dataUrl: url, hex: null, size: e.size, truncated: false });
    if (name.endsWith('.md')) return text(D.README_TEXT, 'text/markdown');
    if (name.endsWith('.rs') || name.endsWith('.toml')) return text(D.RUST_TEXT, 'text/x-rust');
    if (/\.(ts|js|svelte|json|sh|ps1|css|html)$/.test(name)) return text(D.CODE_TEXT, 'text/typescript');
    if (name.endsWith('.csv')) return text(D.CSV_TEXT, 'text/csv');
    if (/\.(txt|ini|srt|example)$/.test(name) || name.endsWith('license')) return text(D.NOTES_TEXT, 'text/plain');
    if (name.includes('logo') || name.endsWith('.svg')) return img(D.logoDataUrl(), 'image/png');
    if (name.includes('pantalla')) return img(D.screenshotDataUrl(), 'image/png');
    if (/\.(jpg|jpeg|png|heic|webp|tif)$/.test(name)) return img(D.photoDataUrl(e.index), 'image/jpeg');
    const header = name.endsWith('.pdf')
      ? [0x25, 0x50, 0x44, 0x46, 0x2d, 0x31, 0x2e, 0x37, 0x0a]
      : name.endsWith('.exe')
        ? [0x4d, 0x5a, 0x90, 0x00, 0x03, 0x00, 0x00, 0x00, 0x04, 0x00]
        : name.endsWith('.zip') || name.endsWith('x')
          ? [0x50, 0x4b, 0x03, 0x04, 0x14, 0x00, 0x08, 0x00]
          : [0x00, 0x00, 0x00, 0x20, 0x66, 0x74, 0x79, 0x70];
    void a;
    return { kind: 'binary', mime: 'application/octet-stream', text: null, dataUrl: null, hex: D.hexDump(e.index + 1, header), size: e.size, truncated: e.size > 512 };
  }

  const isWin = true;
  void isWin;

  if (demoName === 'update-banner') {
    setTimeout(() => {
      const lang = settings.language === 'system' ? 'es' : settings.language;
      const n = UPDATE_NOTICE[lang] ?? UPDATE_NOTICE.es;
      emit('app://update-available', { version: '0.3.1', notes: null, date: null, auto: true, title: n.title, text: n.text.replace('{version}', '0.2.0') });
    }, 700);
  }

  const backend: Backend = {
    isMock: true,
    windowLabel: 'main',

    async openArchive(path, password) {
      await delay(220);
      const lower = path.toLowerCase();
      if (lower === D.DEMO_CORRUPT.toLowerCase())
        throw err('corrupt', 'No se encontró el directorio central: el archivo está truncado (faltan 1,8 MB al final).');
      if (!/\.(zip|7z|rar|tar|gz|tgz|xz|bz2|zst|001)$/i.test(lower))
        throw err('notAnArchive', `«${hostBasename(path)}» no es un archivo comprimido.`);
      const locked = lower === D.DEMO_LOCKED.toLowerCase();
      // archives with hidden names are first tried with the saved passwords
      if (locked && password === undefined && savedPw.includes(D.MOCK_PASSWORD)) password = D.MOCK_PASSWORD;
      if (locked && password === undefined) throw err('passwordRequired', 'Este archivo tiene los nombres cifrados.');
      if (locked && password !== D.MOCK_PASSWORD) throw err('wrongPassword', 'La contraseña no es correcta.');
      const format = D.formatOf(path);
      const nested = lower.startsWith(D.TEMP.toLowerCase());
      const entries = nested
        ? D.nestedEntries()
        : lower === D.DEMO_RAR.toLowerCase()
          ? D.rarEntries()
          : locked
            ? D.lockedEntries()
            : lower === D.DEMO_TAR.toLowerCase()
              ? D.tarEntries()
              : D.auroraEntries();
      const a: MockArchive = {
        id: nextArchive++,
        path,
        format,
        entries,
        comment: format === 'zip' && !nested ? 'Proyecto Aurora · copia del 22/10/2026\nNo compartir la carpeta Privado.' : null,
        password: password ?? null,
        needsPassword: locked,
      };
      archives.set(a.id, a);
      const snap = snapshot(a);
      if (!nested) touchRecent(path, snap.info.archiveSize, format);
      return snap;
    },
    async closeArchive(id) {
      archives.delete(id);
    },
    async setPassword(id, password) {
      const a = get(id);
      if (a.needsPassword && password !== D.MOCK_PASSWORD) throw err('wrongPassword', 'La contraseña no es correcta.');
      a.password = password;
      return snapshot(a);
    },
    async reloadArchive(id) {
      return snapshot(get(id));
    },
    async extract(id, options: ExtractOptions, deleteAfter) {
      const a = get(id);
      const files = selectEntries(a, options.selection);
      if (files.some((f) => f.encrypted) && !a.password)
        throw err('passwordRequired', 'Algunos archivos están cifrados.');
      const bytes = files.reduce((s, f) => s + f.size, 0);
      const readme = files.find((f) => f.path === 'LÉEME.md');
      return runJob({
        files: files.map((f) => f.path),
        bytes,
        phase: 'extract',
        durationMs: 2200,
        conflictAt:
          options.overwrite === 'ask' && readme && !(demoName.startsWith('lowspace') && !options.saveSpace) ? { index: Math.min(4, files.length - 1), archivePath: readme.path, dest: options.dest } : null,
        fail: demoName.startsWith('lowspace') && !options.saveSpace ? { kind: 'noSpace', message: 'not enough free space', needed: bytes, free: Math.round(bytes * 0.6) } : undefined,
        result: () => {
          const used = !!options.saveSpace && !options.selection.length;
          if ((deleteAfter || used) && !options.selection.length) {
            recents = recents.filter((r) => r.path !== a.path);
            archives.delete(id);
          }
          return { files: files.length, dirs: 9, bytes, skipped: 0, warnings: [], dest: options.dest, elapsedMs: 2200, saveSpace: used, archiveRemoved: used, freedBytes: used ? snapshot(a).info.archiveSize : 0 };
        },
      });
    },
    async spaceCheck(id, options) {
      const a = get(id);
      const needed = selectEntries(a, options.selection).reduce((s, f) => s + f.size, 0);
      const low = demoName.startsWith('lowspace');
      const reason = options.selection.length ? 'selection' : a.format === 'sevenZ' ? 'solid' : a.format.startsWith('tar') && a.format !== 'tar' ? 'format' : null;
      return {
        needed,
        free: low ? Math.round(needed * 0.6) : 182_000_000_000,
        archiveSize: snapshot(a).info.archiveSize,
        sameDisk: true,
        fs: 'ntfs',
        tooLarge: null,
        saveSpace: reason ? null : { mode: a.format === 'rar' ? 'volumes' : 'punch', peak: Math.round(needed * 0.45) },
        saveSpaceReason: reason,
      };
    },
    async spaceCheckFile() {
      return { needed: 4_200_000_000, free: 182_000_000_000, archiveSize: 3_100_000_000, sameDisk: true, fs: 'ntfs', tooLarge: null, saveSpace: { mode: 'punch', peak: 1_300_000_000 }, saveSpaceReason: null };
    },
    async pendingJobs() {
      return pendingList;
    },
    async resumeJob(id, password) {
      const p = pendingList.find((j) => j.id === id);
      if (!p) throw err('other', 'Ese trabajo ya no existe.');
      const fail = p.needsPassword && password !== D.MOCK_PASSWORD ? err('wrongPassword', 'La contraseña no es correcta.') : undefined;
      return runJob({
        files: [hostBasename(p.archive)],
        bytes: p.bytesTotal - p.bytesDone,
        phase: p.kind === 'create' ? 'compress' : 'extract',
        durationMs: 2000,
        fail,
        result: () => {
          pendingList = pendingList.filter((j) => j.id !== id);
          if (p.kind === 'create') return { kind: 'create', output: p.archive, volumes: [p.archive], files: p.filesTotal, inputBytes: p.bytesTotal, outputBytes: Math.round(p.bytesTotal * 0.7), elapsedMs: 2000, movedFiles: p.filesTotal, warnings: [] };
          return { kind: 'extract', files: p.filesTotal, dirs: 4, bytes: p.bytesTotal, skipped: 0, warnings: [], dest: p.target, elapsedMs: 2000, saveSpace: p.consuming, archiveRemoved: p.consuming, freedBytes: p.consuming ? Math.round(p.bytesTotal * 0.6) : 0 };
        },
      });
    },
    async discardJob(id) {
      return runJob({ files: [], bytes: 1, phase: 'extract', durationMs: 600, result: () => {
        pendingList = pendingList.filter((j) => j.id !== id);
        return null;
      } });
    },
    async extractFiles(paths, dest, smart, folder = false) {
      const items: BatchItem[] = paths.map((p, i) => {
        const name = stripArchiveExt(hostBasename(p));
        const parent = dest ?? hostDirname(p);
        if (/descarga-incompleta/i.test(p))
          return { archive: p, dest: null, files: 0, error: err('corrupt', 'El archivo está truncado (faltan 1,8 MB al final).') };
        return { archive: p, dest: smart || folder ? hostJoin(parent, name) : parent, files: 12 + ((i * 37) % 90), error: null };
      });
      return runJob({
        files: paths.map(hostBasename),
        bytes: 380_000_000 * paths.length,
        phase: 'extract',
        durationMs: 1400 + paths.length * 500,
        result: () => items,
      });
    },
    async scanArchive(id) {
      const a = get(id);
      const files = a.entries.filter((e) => !e.isDir);
      const mode = hashDemo.get('demo');
      const report: ScanReport =
        mode === 'scan-unavailable'
          ? { available: false, clean: false, threats: [], files: 0 }
          : mode === 'scan-threats'
            ? {
                available: true,
                clean: false,
                threats: ['Herramientas/AstraSetup-1.4.0.exe: Trojan:Win32/Wacatac.B!ml', 'Herramientas/drivers.zip › red/bluetooth-23.60.exe: PUA:Win32/Presenoker'],
                files: files.length,
              }
            : { available: true, clean: true, threats: [], files: files.length };
      return runJob({
        files: ['Extrayendo a una carpeta temporal…', ...files.map((f) => f.path), 'Microsoft Defender analizando…'],
        bytes: files.reduce((s, f) => s + f.size, 0),
        phase: 'scan',
        durationMs: 2400,
        result: () => report,
      });
    },
    async findInArchives(root, pattern, recursive) {
      const pat = pattern.trim().toLowerCase();
      const re = pat.includes('*') || pat.includes('?')
        ? new RegExp('^' + pat.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$')
        : null;
      const match = (name: string) => (re ? re.test(name.toLowerCase()) : name.toLowerCase().includes(pat));
      const sources: [string, Entry[]][] = [
        [D.DEMO_ARCHIVE, D.auroraEntries()],
        [D.DEMO_RAR, D.rarEntries()],
        [D.DEMO_TAR, D.tarEntries()],
        [`${D.DOWNLOADS}\\fotos-boda.zip`, D.rarEntries().map((e) => ({ ...e, path: e.path.replace(/^.*\//, 'boda/') }))],
      ];
      const pool = recursive ? sources : sources.slice(0, 2);
      const found = pool.flatMap(([archive, entries]) =>
        entries.filter((e) => !e.isDir && match(e.path.split('/').pop() ?? '')).map((e) => ({ archive, path: e.path, size: e.size, modified: e.modified })),
      );
      const report: FindReport = { found, archivesSearched: pool.length + 3, skipped: recursive ? [D.DEMO_LOCKED, D.DEMO_CORRUPT] : [] };
      void root;
      return runJob({
        files: pool.map(([p]) => hostBasename(p)),
        bytes: 900_000_000,
        phase: 'find',
        durationMs: 1800,
        result: () => report,
      });
    },
    async extractToTemp(id, paths) {
      get(id);
      await delay(250);
      return paths.map((p) => hostJoin(D.TEMP, hostBasename(p)));
    },
    async writeTextFile(path, contents) {
      await delay(60);
      written.set(path, contents);
      (globalThis as unknown as { __astraLastWritten?: string }).__astraLastWritten = contents;
      console.info('[mock] writeTextFile', path, contents.length, 'chars');
    },
    async savedPasswords() {
      return { supported: true, passwords: [...savedPw] };
    },
    async setSavedPasswords(passwords) {
      savedPw = [...new Set(passwords.filter(Boolean))];
      return { supported: true, passwords: [...savedPw] };
    },
    async trySavedPasswords(id) {
      await delay(120);
      const a = get(id);
      const needs = a.needsPassword || a.entries.some((e) => e.encrypted);
      if (!needs || a.password) return snapshot(a);
      // the Aurora demo accepts any of the saved passwords; the locked 7z only "astra"
      const ok = a.needsPassword ? savedPw.includes(D.MOCK_PASSWORD) : savedPw.length > 0 && hashDemo.get('saved') === '1';
      if (!ok) return null;
      a.password = a.needsPassword ? D.MOCK_PASSWORD : savedPw[0];
      return snapshot(a);
    },
    async dragOut() {
      throw err('unsupported', 'native drag');
    },
    async startDrag(paths) {
      console.info('[mock] startDrag', paths);
    },
    async folderDestination(path) {
      return hostJoin(hostDirname(path), stripArchiveExt(hostBasename(path)));
    },
    async smartDestination(id, parent) {
      const a = get(id);
      const tops = new Set(a.entries.map((e) => e.path.split('/')[0]));
      const base = stripArchiveExt(hostBasename(a.path));
      return tops.size === 1 ? parent : hostJoin(parent, base);
    },
    async testArchive(id) {
      const a = get(id);
      const files = a.entries.filter((e) => !e.isDir);
      const bytes = files.reduce((s, f) => s + f.size, 0);
      return runJob({
        files: files.map((f) => f.path),
        bytes,
        phase: 'test',
        durationMs: 1600,
        result: () => ({ ok: files.length, bytes, failed: [], elapsedMs: 1600 }),
      });
    },
    async createArchive(o: CreateOptions) {
      if (o.sfx && (o.format !== 'zip' || o.password || o.volumeSize))
        throw err('unsupported', 'Los autoextraíbles solo admiten ZIP sin contraseña ni volúmenes.');
      const names = o.sources.map(hostBasename);
      const input = 486_220_118;
      const factor = o.level === 'store' ? 1 : o.format === 'sevenZ' || o.format === 'tarXz' ? 0.52 : 0.64;
      return runJob({
        files: Array.from({ length: 48 }, (_, i) => `${names[0] ?? 'archivo'}/IMG_${4000 + i}.jpg`),
        bytes: input,
        phase: 'compress',
        durationMs: 2400,
        result: () => ({
          output: o.output,
          volumes: o.volumeSize ? [o.output + '.001', o.output + '.002'] : [o.output],
          files: 48,
          inputBytes: input,
          outputBytes: Math.round(input * factor),
          elapsedMs: 2400,
        }),
      });
    },
    async suggestOutput(sources, format) {
      const first = sources[0] ?? `${D.DESKTOP}\\Archivo`;
      const dir = hostDirname(first) || D.DESKTOP;
      const base = stripArchiveExt(hostBasename(first)).replace(/\.[^.]+$/, '') || 'Archivo';
      return hostJoin(dir, base + FORMAT_EXT[format]);
    },
    async editArchive(id, ops, _password) {
      const a = get(id);
      const files: string[] = [];
      let maxIndex = Math.max(0, ...a.entries.map((e) => e.index));
      const now = Math.floor(Date.now() / 1000);
      for (const op of ops) {
        if (op.op === 'delete') {
          const sel = op.paths.map(normalizePath);
          a.entries = a.entries.filter((e) => !sel.some((s) => e.path === s || e.path.startsWith(s + '/')));
          files.push(...sel);
        } else if (op.op === 'rename') {
          const from = normalizePath(op.from);
          const to = normalizePath(op.to);
          for (const e of a.entries) {
            if (e.path === from) e.path = to;
            else if (e.path.startsWith(from + '/')) e.path = to + e.path.slice(from.length);
          }
          files.push(to);
        } else if (op.op === 'newFolder') {
          a.entries.push({ index: ++maxIndex, path: normalizePath(op.path), isDir: true, size: 0, packed: 0, modified: now, crc32: null, method: null, encrypted: false, isSymlink: false });
        } else if (op.op === 'add') {
          for (const src of op.sources) {
            const name = hostBasename(src);
            const size = 120_000 + ((name.length * 7919) % 900_000);
            const path = normalizePath(op.into ? `${op.into}/${name}` : name);
            a.entries = a.entries.filter((e) => e.path !== path);
            a.entries.push({ index: ++maxIndex, path, isDir: false, size, packed: Math.round(size * (isIncompressible(name) ? 0.99 : 0.42)), modified: now, crc32: (size * 2654435761) >>> 0, method: 'Deflate', encrypted: false, isSymlink: false });
            files.push(path);
          }
        } else if (op.op === 'comment') {
          a.comment = op.text || null;
        }
      }
      return runJob({ files: files.length ? files : ['comentario'], bytes: 24_000_000, phase: 'edit', durationMs: 900, result: () => snapshot(a) });
    },
    async convertArchive(id, o) {
      const a = get(id);
      const files = a.entries.filter((e) => !e.isDir);
      const bytes = files.reduce((s, f) => s + f.size, 0);
      return runJob({
        files: files.map((f) => f.path),
        bytes,
        phase: 'convert',
        durationMs: 2400,
        result: () => ({ output: o.output, volumes: [o.output], files: files.length, inputBytes: bytes, outputBytes: Math.round(bytes * 0.71), elapsedMs: 2400 }),
      });
    },
    async repairArchive(path, output) {
      const out = output ?? hostJoin(hostDirname(path), stripArchiveExt(hostBasename(path)) + ' (reparado).zip');
      return runJob({
        files: ['Escaneando cabeceras locales…'],
        bytes: 4_402_118,
        phase: 'repair',
        durationMs: 1800,
        result: () => ({ recovered: 37, damaged: ['Vídeos/demo-producto.mp4', 'Fotos/Viaje Lisboa/tranvía 28.mov'], usedCentralDirectory: false, output: out }),
      });
    },
    async previewEntry(id, index) {
      await delay(80);
      const a = get(id);
      const e = a.entries.find((x) => x.index === index);
      if (!e) throw err('other', 'Elemento no encontrado');
      if (e.encrypted && !a.password) throw err('passwordRequired', 'Este archivo está cifrado.');
      return previewFor(a, e);
    },
    async openEntry(id, index) {
      const a = get(id);
      const e = a.entries.find((x) => x.index === index);
      if (e?.encrypted && !a.password) throw err('passwordRequired', 'Este archivo está cifrado.');
      await delay(150);
    },
    async hashFiles(paths) {
      const results: HashResult[] = paths.map((p, i) => {
        const h = (seed: number, len: number) => {
          let s = (seed * 2654435761 + p.length * 40503) >>> 0;
          let out = '';
          while (out.length < len) {
            s = (s * 1664525 + 1013904223) >>> 0;
            out += s.toString(16).padStart(8, '0');
          }
          return out.slice(0, len);
        };
        return { path: p, size: 1_204_998 + i * 734_221, crc32: h(i + 1, 8).toUpperCase(), sha256: h(i + 11, 64), blake3: h(i + 23, 64), error: null };
      });
      return runJob({ files: paths, bytes: results.reduce((s, r) => s + r.size, 0), phase: 'hash', durationMs: 1200, result: () => results });
    },
    async benchmark() {
      return runJob({ files: D.BENCH.rows.map((r) => `${r.codec} · ${r.level}`), bytes: 600_000_000, phase: 'benchmark', durationMs: 3000, result: () => D.BENCH });
    },
    async splitFile(path, size) {
      const total = 2_400_000_000;
      const parts = Math.ceil(total / size);
      return runJob({ files: Array.from({ length: parts }, (_, i) => `${hostBasename(path)}.${String(i + 1).padStart(3, '0')}`), bytes: total, phase: 'split', result: () => Array.from({ length: parts }, (_, i) => `${path}.${String(i + 1).padStart(3, '0')}`) });
    },
    async joinFiles(path) {
      return runJob({ files: [hostBasename(path)], bytes: 2_400_000_000, phase: 'join', result: () => path.replace(/\.001$/, '') });
    },
    async cancelJob(jobId) {
      const j = jobs.get(jobId);
      if (!j) return;
      j.cancelled = true;
      j.conflictResolve?.('cancel');
    },
    async answerConflict(jobId, choice, applyToAll) {
      const j = jobs.get(jobId);
      if (!j) return;
      if (applyToAll) j.applyAll = choice;
      j.conflictResolve?.(choice);
    },
    async getSettings() {
      return { ...settings };
    },
    async setSettings(s) {
      settings = { ...s };
      try {
        localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
      } catch {
        /* storage blocked */
      }
      return { ...settings };
    },
    async startupRequest() {
      if (startupConsumed) return { action: 'none', paths: [], standalone: false };
      startupConsumed = true;
      return startup;
    },
    async recentArchives() {
      return recents.map((r) => ({ ...r }));
    },
    async clearRecent() {
      recents = [];
    },
    async revealPath(path) {
      console.info('[mock] revealPath', path);
    },
    async showFolder(path) {
      console.info('[mock] showFolder', path);
    },
    async openPath(path) {
      console.info('[mock] openPath', path);
    },
    async shellIntegration() {
      return { ...shell };
    },
    async setShellIntegration(contextMenu, associations) {
      shell = { supported: true, contextMenu, associations: [...associations], defaults: shell.defaults.filter((f) => associations.includes(f)) };
      return { ...shell };
    },
    async makeDefaultApp() {
      const all: Format[] = ['zip', 'sevenZ', 'rar', 'tar', 'tarGz', 'tarXz', 'tarBz2', 'tarZst', 'gz', 'xz', 'bz2', 'zst', 'cab', 'arj', 'lzh', 'z', 'lz', 'tarZ', 'tarLz', 'uue'];
      const associations = [...new Set([...shell.associations, ...all])];
      // Windows keeps .zip for itself until the user confirms in Settings.
      shell = { supported: true, contextMenu: shell.contextMenu, associations, defaults: associations.filter((f) => f !== 'zip') };
      return { status: { ...shell }, openedSettings: true };
    },
    async systemInfo() {
      return {
        os: 'windows',
        threads: 12,
        version: '0.2.1',
        mica: true,
        home: D.HOME,
        desktop: D.DESKTOP,
        downloads: D.DOWNLOADS,
        documents: D.DOCUMENTS,
      };
    },
    async pathInfo(paths) {
      return paths.map((p) => {
        const name = hostBasename(p);
        const isArchive = /\.(zip|7z|rar|tar|gz|tgz|xz|bz2|zst|001)$/i.test(name);
        const isDir = !/\.[a-z0-9]{1,5}$/i.test(name);
        return { path: p, name, isDir, size: isDir ? 186_440_221 : 2_402_118 + name.length * 1000, isArchive };
      });
    },

    async languages() {
      const sys = (typeof navigator !== 'undefined' ? navigator.language : 'es').toLowerCase();
      const base = sys.slice(0, 2);
      const codes = LANGUAGE_NAMES.map(([c]) => c);
      const system = codes.includes(base) ? base : base === 'gl' || base === 'eu' ? 'es' : 'en';
      return { current: settings.language === 'system' ? system : settings.language, system, available: LANGUAGE_NAMES.map(([c, n]) => [c, n] as [string, string]) };
    },
    async updateInfo() {
      return {
        current: '0.2.1',
        supported: updateMode !== 'unsupported',
        automatic: updateMode !== 'unsupported',
      };
    },
    async updateCheck() {
      await delay(900);
      if (updateMode === 'norelease') throw 'noRelease';
      if (updateMode === 'unsupported') throw 'unsupported';
      if (updateMode === 'error') throw 'network';
      if (updateMode === 'uptodate') return null;
      return {
        version: '0.3.1',
        date: '2026-10-29',
        notes:
          '- Vista previa de PDF y vídeos en Vista rápida\n- Extracción de RAR hasta un 30 % más rápida\n- Nuevo idioma: euskera\n- Corrige el orden de los nombres con números',
      };
    },
    async updateInstall() {
      if (installing) throw 'busy';
      installing = true;
      const total = 14_682_112;
      let done = 0;
      const stopAt = demoName === 'updates-downloading' ? 0.58 : 1;
      while (done < total * stopAt) {
        await delay(90);
        done = Math.min(total, done + 520_000 + Math.round(Math.random() * 180_000));
        emit('app://update-progress', { kind: 'downloading', done: Math.min(done, total), total });
      }
      if (stopAt < 1) return new Promise<void>(() => {});
      await delay(200);
      emit('app://update-progress', { kind: 'installing' });
      // a real install restarts the app and never returns
      return new Promise<void>(() => {});
    },
    async updateHold() {},
    running: () => 0,
    async whatsNew() {
      if (whatsNewShown) return null;
      const lang = settings.language === 'system' ? (await this.languages()).system : settings.language;
      return { version: '0.2.1', items: WHATS_NEW_020[lang] ?? WHATS_NEW_020.en };
    },
    async whatsNewSeen() {
      whatsNewShown = true;
    },

    async listen(event, handler) {
      let set = handlers.get(event);
      if (!set) handlers.set(event, (set = new Set()));
      const h = handler as Handler;
      set.add(h);
      return () => set!.delete(h);
    },

    async pickOpen(o) {
      await delay(120);
      if (o.directory) return [o.multiple ? `${D.DESKTOP}\\Fotos Lisboa` : D.DESKTOP];
      const wantsArchive = o.filters?.some((f) => f.extensions.includes('zip'));
      if (wantsArchive) return [D.DEMO_ARCHIVE];
      return o.multiple
        ? [`${D.DESKTOP}\\Fotos Lisboa`, `${D.DESKTOP}\\presupuesto.xlsx`, `${D.DESKTOP}\\notas.txt`]
        : [`${D.DOWNLOADS}\\ubuntu-24.04-desktop-amd64.iso`];
    },
    async pickSave(o) {
      await delay(120);
      return o.defaultPath ?? `${D.DESKTOP}\\Archivo.zip`;
    },

    window: {
      async minimize() {},
      async toggleMaximize() {},
      async close() {},
      async isMaximized() {
        return false;
      },
      async onResized() {
        return () => {};
      },
      async setCompact() {},
      async fitStandalone() {},
      async setTheme() {},
    },
  };

  return backend;
}

export const MOCK_PATHS = {
  home: D.HOME,
  desktop: D.DESKTOP,
  downloads: D.DOWNLOADS,
  documents: D.DOCUMENTS,
  archive: D.DEMO_ARCHIVE,
  locked: D.DEMO_LOCKED,
  corrupt: D.DEMO_CORRUPT,
  rar: D.DEMO_RAR,
  tar: D.DEMO_TAR,
  batch: D.DEMO_BATCH,
  temp: D.TEMP,
  password: D.MOCK_PASSWORD,
};
