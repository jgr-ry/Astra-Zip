// Exact types of the UI ⇄ engine contract (docs/API.md).

export type ErrorKind =
  | 'io'
  | 'passwordRequired'
  | 'wrongPassword'
  | 'corrupt'
  | 'unsupported'
  | 'notAnArchive'
  | 'cancelled'
  | 'unsafePath'
  | 'busy'
  /** stopped but kept: it can be continued (Pending jobs) */
  | 'paused'
  /** the disk filled up while writing: free some room and continue */
  | 'diskFull'
  /** checked before starting: not enough room (needed/free say how much) */
  | 'noSpace'
  /** a file is bigger than the destination allows (FAT32: 4 GB) */
  | 'fileTooLarge'
  | 'other';

export interface AzError {
  kind: ErrorKind;
  message: string;
  /** noSpace: bytes the job needs and bytes free */
  needed?: number;
  free?: number;
}

export type Format =
  | 'zip'
  | 'sevenZ'
  | 'rar'
  | 'tar'
  | 'tarGz'
  | 'tarXz'
  | 'tarBz2'
  | 'tarZst'
  | 'gz'
  | 'xz'
  | 'bz2'
  | 'zst'
  // Read-only, as in WinRAR:
  | 'iso'
  | 'cab'
  | 'arj'
  | 'lzh'
  | 'z'
  | 'lz'
  | 'tarZ'
  | 'tarLz'
  | 'uue';
export type Level = 'store' | 'fastest' | 'fast' | 'normal' | 'maximum' | 'ultra';
export type ZipMethod = 'store' | 'deflate' | 'zstd';
export type Overwrite = 'ask' | 'replace' | 'skip' | 'rename' | 'newer';

export interface Entry {
  /** stable id inside the open archive */
  index: number;
  /** "folder/sub/file.txt" — no leading/trailing "/" */
  path: string;
  isDir: boolean;
  size: number;
  packed: number | null;
  /** unix seconds */
  modified: number | null;
  crc32: number | null;
  method: string | null;
  encrypted: boolean;
  isSymlink: boolean;
}

export interface ArchiveInfo {
  format: Format;
  path: string;
  archiveSize: number;
  files: number;
  dirs: number;
  unpacked: number;
  packed: number;
  encrypted: boolean;
  encryptedNames: boolean;
  solid: boolean;
  volumes: number;
  comment: string | null;
  methods: string[];
}

export interface OpenedArchive {
  id: number;
  info: ArchiveInfo;
  entries: Entry[];
  canEdit: boolean;
}

export interface ProgressSnapshot {
  bytesTotal: number;
  bytesDone: number;
  filesTotal: number;
  filesDone: number;
  current: string;
  phase: string;
  elapsedMs: number;
  /** bytes/s */
  speed: number;
}

export interface ExtractOptions {
  dest: string;
  /** archive paths (files or folders); [] = everything */
  selection: string[];
  /** folder being viewed; paths become relative to it */
  base: string | null;
  flatten: boolean;
  overwrite: Overwrite;
  keepBroken: boolean;
  /** 0 = auto */
  threads: number;
  /** use the archive up while extracting (no room needed for both; it is deleted at the end) */
  saveSpace?: boolean;
  /** saving space: check every file before any of the archive is given back */
  verifyFirst?: boolean;
}

export type ConsumeMode = 'punch' | 'truncate' | 'volumes';

/** Room for an extraction, checked before it starts. */
export interface SpaceCheck {
  needed: number;
  free: number | null;
  archiveSize: number;
  sameDisk: boolean;
  fs: 'fat32' | 'exFat' | 'ntfs' | 'other';
  /** a file too big for the destination (FAT32) */
  tooLarge: string | null;
  saveSpace: { mode: ConsumeMode; peak: number } | null;
  /** selection | otherDisk | readOnly | linked | format | solid | singleVolume | layout | noJournal */
  saveSpaceReason: string | null;
}

/** A job that stopped before its end (crash, power cut, full disk, paused). */
export interface PendingJob {
  id: string;
  created: number;
  kind: 'extract' | 'create' | 'append' | 'split' | 'join';
  archive: string;
  target: string;
  bytesTotal: number;
  bytesDone: number;
  filesTotal: number;
  filesDone: number;
  /** the archive is being used up (it can't go back to whole) */
  consuming: boolean;
  /** originals are deleted as they go into the archive */
  moving: boolean;
  needsPassword: boolean;
}

export type JobOutcome =
  | ({ kind: 'extract' } & ExtractReport)
  | ({ kind: 'create' } & CreateReport)
  | { kind: 'restored'; archive: string }
  | { kind: 'pieces'; paths: string[] };

export interface CreateOptions {
  output: string;
  format: Format;
  sources: string[];
  level: Level;
  zipMethod: ZipMethod;
  password: string | null;
  encryptNames: boolean;
  solid: boolean;
  threads: number;
  volumeSize: number | null;
  comment: string;
  exclude: string[];
  smartStore: boolean;
  deleteSources: boolean;
  /** ZIP: move files in, deleting each original once it is safely in the archive */
  moveFiles?: boolean;
  rootFolder: string | null;
  overwrite: boolean;
  /** self-extracting .exe (ZIP only, no password, no volumes); output gets .exe */
  sfx: boolean;
  /** leave null: the app supplies its bundled extractor */
  sfxStub: string | null;
}

export type EditOp =
  | { op: 'add'; sources: string[]; into: string }
  | { op: 'delete'; paths: string[] }
  | { op: 'rename'; from: string; to: string }
  | { op: 'newFolder'; path: string }
  | { op: 'comment'; text: string };

export interface Conflict {
  path: string;
  archivePath: string;
  existingSize: number;
  existingModified: number | null;
  newSize: number;
  newModified: number | null;
}
export type ConflictChoice = 'replace' | 'skip' | 'rename' | 'cancel';

export interface Preview {
  kind: 'text' | 'image' | 'binary';
  mime: string;
  text: string | null;
  dataUrl: string | null;
  hex: string | null;
  size: number;
  truncated: boolean;
}

export type Theme = 'system' | 'light' | 'dark';
export const LANGUAGE_CODES = ['es', 'en', 'ca', 'fr', 'de', 'it', 'pt'] as const;
export type LanguageCode = (typeof LANGUAGE_CODES)[number];
export type Language = 'system' | LanguageCode;
export type Accent = 'blue' | 'purple' | 'pink' | 'red' | 'orange' | 'yellow' | 'green' | 'graphite';

export interface Settings {
  theme: Theme;
  language: Language;
  accent: Accent;
  defaultFormat: Format;
  defaultLevel: Level;
  defaultZipMethod: ZipMethod;
  threads: number;
  smartStore: boolean;
  afterExtract: 'nothing' | 'openFolder';
  overwrite: Overwrite;
  confirmDelete: boolean;
  showHidden: boolean;
  /** background update checks (start + every 6 h) */
  checkUpdates: boolean;
  /** install them by itself when nobody is using the PC */
  autoUpdate: boolean;
  /** first-run setup finished */
  setupDone: boolean;
}

export interface Languages {
  current: string;
  /** resolved system language (one of the available codes) */
  system: string;
  /** [code, nativeName] */
  available: [string, string][];
}

export interface UpdateInfo {
  current: string;
  /** false off Windows (package manager updates it) */
  supported: boolean;
  /** this copy can install its updates by itself */
  automatic: boolean;
}

export interface UpdateManifest {
  version: string;
  notes: string | null;
  date: string | null;
}

export type UpdateCheckError = 'network' | 'server' | 'noBuild' | 'noRelease' | 'unsupported' | 'busy';
export type UpdateInstallError = 'corrupt' | 'disk' | 'network' | 'server' | 'install' | 'noUpdate' | 'busy' | 'jobsRunning';

export type UpdateProgress = { kind: 'downloading'; done: number; total: number | null } | { kind: 'installing' };

export interface UpdateAvailableEvent {
  version: string;
  notes: string | null;
  date: string | null;
  /** it is being downloaded and will install itself */
  auto: boolean;
  title: string;
  text: string;
}

export interface WhatsNew {
  version: string;
  items: string[];
}

export type StartupAction =
  | 'none'
  | 'open'
  | 'extractHere'
  | 'extractSmart'
  | 'extractFolder'
  | 'extractTo'
  | 'compress'
  | 'compressTo';

export interface StartupRequest {
  action: StartupAction;
  paths: string[];
  /** launched just for this job from Explorer: the window may close itself when done */
  standalone: boolean;
}

export interface RecentArchive {
  path: string;
  /** unix seconds (assumed, see docs) */
  openedAt: number;
  size: number;
  format: Format;
}

export interface ShellIntegration {
  supported: boolean;
  contextMenu: boolean;
  associations: Format[];
  /** Formats Windows really opens with Astra Zip (a choice made in Windows wins over ours). */
  defaults: Format[];
}

export interface MakeDefaultResult {
  status: ShellIntegration;
  /** Windows' Settings page was opened so the user can confirm the formats Windows keeps. */
  openedSettings: boolean;
}

export interface SystemInfo {
  os: 'windows' | 'macos' | 'linux';
  threads: number;
  version: string;
  /** Mica / vibrancy active → transparent page background */
  mica: boolean;
  home: string | null;
  desktop: string | null;
  downloads: string | null;
  documents: string | null;
}

export interface PathInfo {
  path: string;
  name: string;
  isDir: boolean;
  size: number;
  isArchive: boolean;
}

export interface HashResult {
  path: string;
  size: number;
  crc32: string;
  sha256: string;
  blake3: string;
  error: string | null;
}

export interface BenchRow {
  codec: string;
  level: string;
  compressMBs: number;
  decompressMBs: number;
  ratio: number;
}
export interface BenchResult {
  threads: number;
  rows: BenchRow[];
}

export interface ExtractReport {
  files: number;
  dirs: number;
  bytes: number;
  skipped: number;
  warnings: string[];
  dest: string;
  elapsedMs: number;
  saveSpace?: boolean;
  /** used up while extracting and gone now */
  archiveRemoved?: boolean;
  freedBytes?: number;
}
export interface TestReport {
  ok: number;
  bytes: number;
  failed: { path: string; error: string }[];
  elapsedMs: number;
}
export interface CreateReport {
  output: string;
  volumes: string[];
  files: number;
  inputBytes: number;
  outputBytes: number;
  elapsedMs: number;
  /** originals deleted because they were moved in */
  movedFiles?: number;
  warnings?: string[];
}
export interface RepairReport {
  recovered: number;
  damaged: string[];
  usedCentralDirectory: boolean;
  output: string;
}

export interface BatchItem {
  archive: string;
  dest: string | null;
  files: number;
  error: AzError | null;
  /** files that could not be extracted (damaged…) though the rest came out */
  warnings?: string[];
}

export interface ScanReport {
  /** false when Microsoft Defender could not be found */
  available: boolean;
  clean: boolean;
  threats: string[];
  files: number;
}

export interface FoundItem {
  archive: string;
  path: string;
  size: number;
  modified: number | null;
}
export interface FindReport {
  found: FoundItem[];
  archivesSearched: number;
  skipped: string[];
}

export interface SavedPasswords {
  supported: boolean;
  passwords: string[];
}

// ---- events ----
export interface JobProgressEvent {
  jobId: number;
  progress: ProgressSnapshot;
}
export interface JobDoneEvent {
  jobId: number;
  result: unknown;
}
export interface JobErrorEvent {
  jobId: number;
  error: AzError;
}
export interface JobConflictEvent {
  jobId: number;
  conflict: Conflict;
}

export interface EventMap {
  'job://progress': JobProgressEvent;
  'job://done': JobDoneEvent;
  'job://error': JobErrorEvent;
  'job://conflict': JobConflictEvent;
  'app://open': StartupRequest;
  'app://drop': { paths: string[] };
  'app://drag-enter': { paths: string[] };
  'app://drag-leave': Record<string, never>;
  'app://update-progress': UpdateProgress;
  'app://update-available': UpdateAvailableEvent;
  /** A drag-out was dropped: its files are being extracted by this job. */
  'app://drag-job': { jobId: number; name: string };
}
export type EventName = keyof EventMap;
export type Unlisten = () => void;

// ---- UI-side helpers that are not engine commands ----
export interface PickOptions {
  title?: string;
  multiple?: boolean;
  directory?: boolean;
  filters?: { name: string; extensions: string[] }[];
  defaultPath?: string;
}

/** Everything the UI needs from the host. Implemented by tauri.ts and mock.ts. */
export interface Backend {
  readonly isMock: boolean;
  /** This window's label: "main", or "mini-N" for a small Explorer-job window. */
  readonly windowLabel: string;

  openArchive(path: string, password?: string): Promise<OpenedArchive>;
  closeArchive(id: number): Promise<void>;
  setPassword(id: number, password: string): Promise<OpenedArchive>;
  reloadArchive(id: number): Promise<OpenedArchive>;
  extract(id: number, options: ExtractOptions, deleteAfter?: boolean): Promise<number>;
  /** batch: each archive into its own folder (smart) or all into `dest`; job result BatchItem[] */
  /** `folder`: into a folder named after each archive (WinRAR's "Extract to "name\""). */
  extractFiles(paths: string[], dest: string | null, smart: boolean, folder?: boolean, saveSpace?: boolean): Promise<number>;
  /** Room for extracting with these options, and whether saving space works. */
  spaceCheck(id: number, options: ExtractOptions): Promise<SpaceCheck>;
  /** Same for an archive that isn't open (Explorer menu jobs). */
  spaceCheckFile(path: string, dest: string | null, smart: boolean, folder?: boolean): Promise<SpaceCheck>;
  /** Jobs that stopped before their end. */
  pendingJobs(): Promise<PendingJob[]>;
  /** job result JobOutcome */
  resumeJob(id: string, password?: string): Promise<number>;
  /** settles a job without continuing it, losing nothing; job result null */
  discardJob(id: string, password?: string): Promise<number>;
  /** The folder named after an archive, next to it. */
  folderDestination(path: string): Promise<string>;
  /** job result ScanReport */
  scanArchive(id: number): Promise<number>;
  /** job result FindReport */
  findInArchives(root: string, pattern: string, recursive: boolean): Promise<number>;
  /** temp copies of entries (drag-out, nested archives) */
  extractToTemp(id: number, paths: string[]): Promise<string[]>;
  writeTextFile(path: string, contents: string): Promise<void>;
  savedPasswords(): Promise<SavedPasswords>;
  setSavedPasswords(passwords: string[]): Promise<SavedPasswords>;
  /** tries every saved password; null when none works */
  trySavedPasswords(id: number): Promise<OpenedArchive | null>;
  /** OS drag of files out of the window (tauri-plugin-drag). `icon` is a PNG path or data URL. */
  startDrag(paths: string[], icon: string): Promise<void>;
  /**
   * Drags archive entries out (Windows): the drag starts at once and the files
   * are extracted when dropped. Rejects with `unsupported` where that isn't
   * available (then extract first and use startDrag) and with
   * `passwordRequired` when the password must be asked before dragging.
   */
  dragOut(id: number, paths: string[]): Promise<boolean>;
  smartDestination(id: number, parent: string): Promise<string>;
  testArchive(id: number): Promise<number>;
  createArchive(options: CreateOptions): Promise<number>;
  suggestOutput(sources: string[], format: Format): Promise<string>;
  editArchive(id: number, ops: EditOp[], password?: string): Promise<number>;
  convertArchive(id: number, options: CreateOptions): Promise<number>;
  repairArchive(path: string, output: string | undefined, keepDamaged: boolean): Promise<number>;
  previewEntry(id: number, index: number): Promise<Preview>;
  openEntry(id: number, index: number): Promise<void>;
  hashFiles(paths: string[]): Promise<number>;
  benchmark(seconds?: number): Promise<number>;
  splitFile(path: string, size: number): Promise<number>;
  joinFiles(path: string): Promise<number>;
  cancelJob(jobId: number): Promise<void>;
  answerConflict(jobId: number, choice: ConflictChoice, applyToAll: boolean): Promise<void>;
  getSettings(): Promise<Settings>;
  setSettings(settings: Settings): Promise<Settings>;
  startupRequest(): Promise<StartupRequest>;
  recentArchives(): Promise<RecentArchive[]>;
  clearRecent(): Promise<void>;
  revealPath(path: string): Promise<void>;
  openPath(path: string): Promise<void>;
  /** Shows a folder, reusing the Explorer window that already has it (or its parent) open. */
  showFolder(path: string): Promise<void>;
  shellIntegration(): Promise<ShellIntegration>;
  setShellIntegration(contextMenu: boolean, associations: Format[]): Promise<ShellIntegration>;
  makeDefaultApp(): Promise<MakeDefaultResult>;
  systemInfo(): Promise<SystemInfo>;
  pathInfo(paths: string[]): Promise<PathInfo[]>;
  languages(): Promise<Languages>;
  updateInfo(): Promise<UpdateInfo>;
  /** null = up to date; rejects with an UpdateCheckError string */
  updateCheck(): Promise<UpdateManifest | null>;
  /** downloads, verifies, installs and restarts (never resolves on success); rejects with an UpdateInstallError string */
  updateInstall(): Promise<void>;
  /** whether restarting the app now would lose something */
  updateHold(hold: boolean): Promise<void>;
  /** how many commands are still running */
  running(): number;
  whatsNew(): Promise<WhatsNew | null>;
  whatsNewSeen(): Promise<void>;

  listen<E extends EventName>(event: E, handler: (payload: EventMap[E]) => void): Promise<Unlisten>;

  pickOpen(options: PickOptions): Promise<string[] | null>;
  pickSave(options: PickOptions): Promise<string | null>;

  window: {
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    close(): Promise<void>;
    isMaximized(): Promise<boolean>;
    onResized(handler: () => void): Promise<Unlisten>;
    setCompact(compact: boolean): Promise<void>;
    /** Small job window: grow while a question (conflict, password) needs room. */
    fitStandalone(tall: boolean): Promise<void>;
    setTheme(theme: 'light' | 'dark' | null): Promise<void>;
  };
}

export function isAzError(e: unknown): e is AzError {
  return typeof e === 'object' && e !== null && 'kind' in e && 'message' in e;
}

export function toAzError(e: unknown): AzError {
  if (isAzError(e)) return e;
  if (typeof e === 'string') {
    try {
      const parsed = JSON.parse(e);
      if (isAzError(parsed)) return parsed;
    } catch {
      /* not JSON */
    }
    return { kind: 'other', message: e };
  }
  if (e instanceof Error) return { kind: 'other', message: e.message };
  return { kind: 'other', message: String(e) };
}
