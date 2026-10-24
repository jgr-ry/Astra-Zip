# Astra Zip — UI ⇄ engine contract

The UI (Svelte, `ui/`) talks to the Rust side (`crates/azapp`) only through
Tauri `invoke` commands and events listed here. All names are camelCase on the
JS side. Errors are rejected promises carrying `AzError`.

```ts
type AzError = { kind: ErrorKind; message: string };
type ErrorKind =
  | "io" | "passwordRequired" | "wrongPassword" | "corrupt" | "unsupported"
  | "notAnArchive" | "cancelled" | "unsafePath" | "busy" | "other";
// "busy": another task still holds the archive; quick commands (preview,
// drag, destinations, password) give up after ~¼ s instead of freezing.

type Format = "zip" | "sevenZ" | "rar" | "tar" | "tarGz" | "tarXz" | "tarBz2" | "tarZst" | "gz" | "xz" | "bz2" | "zst"
  // read-only, as in WinRAR:
  | "iso" | "cab" | "arj" | "lzh" | "z" | "lz" | "tarZ" | "tarLz" | "uue";
type Level = "store" | "fastest" | "fast" | "normal" | "maximum" | "ultra";
type ZipMethod = "store" | "deflate" | "zstd";
type Overwrite = "ask" | "replace" | "skip" | "rename" | "newer";

interface Entry {
  index: number;          // stable id inside the open archive
  path: string;           // "folder/sub/file.txt" — no leading/trailing "/"
  isDir: boolean;
  size: number;
  packed: number | null;
  modified: number | null; // unix seconds
  crc32: number | null;
  method: string | null;   // "Deflate", "LZMA2", "Store"…
  encrypted: boolean;
  isSymlink: boolean;
}
// NOTE: many archives have no explicit entries for folders. The UI builds the
// folder tree from paths and synthesises missing folders.

interface ArchiveInfo {
  format: Format; path: string; archiveSize: number;
  files: number; dirs: number; unpacked: number; packed: number;
  encrypted: boolean; encryptedNames: boolean; solid: boolean;
  volumes: number; comment: string | null; methods: string[];
}

interface OpenedArchive { id: number; info: ArchiveInfo; entries: Entry[]; canEdit: boolean }

interface ProgressSnapshot {
  bytesTotal: number; bytesDone: number; filesTotal: number; filesDone: number;
  current: string; phase: string; elapsedMs: number; speed: number; // bytes/s
}

interface ExtractOptions {
  dest: string;
  selection: string[];    // archive paths (files or folders); [] = everything
  base: string | null;    // folder being viewed; paths become relative to it
  flatten: boolean;
  overwrite: Overwrite;
  keepBroken: boolean;
  threads: number;        // 0 = auto
}

interface CreateOptions {
  output: string; format: Format; sources: string[];
  level: Level; zipMethod: ZipMethod;
  password: string | null; encryptNames: boolean; solid: boolean;
  threads: number; volumeSize: number | null; comment: string;
  exclude: string[]; smartStore: boolean; deleteSources: boolean;
  rootFolder: string | null; overwrite: boolean;
  sfx: boolean;            // self-extracting .exe (ZIP only, no password, no volumes); output gets .exe
  sfxStub: string | null;  // leave null: the app supplies its bundled extractor
}

type EditOp =
  | { op: "add"; sources: string[]; into: string }      // into = archive folder ("" = root)
  | { op: "delete"; paths: string[] }
  | { op: "rename"; from: string; to: string }          // full archive paths
  | { op: "newFolder"; path: string }
  | { op: "comment"; text: string };

interface Conflict {
  path: string; archivePath: string;
  existingSize: number; existingModified: number | null;
  newSize: number; newModified: number | null;
}
type ConflictChoice = "replace" | "skip" | "rename" | "cancel";

interface Preview {
  kind: "text" | "image" | "binary";
  mime: string;
  text: string | null;      // kind = text
  dataUrl: string | null;   // kind = image
  hex: string | null;       // kind = binary: first 512 bytes as hex dump
  size: number;
  truncated: boolean;
}

interface Settings {
  theme: "system" | "light" | "dark";
  language: "system" | "es" | "en";
  accent: "blue" | "purple" | "pink" | "red" | "orange" | "yellow" | "green" | "graphite";
  defaultFormat: Format; defaultLevel: Level; defaultZipMethod: ZipMethod;
  threads: number; smartStore: boolean;
  afterExtract: "nothing" | "openFolder";
  overwrite: Overwrite;
  confirmDelete: boolean;
  showHidden: boolean;
}

interface StartupRequest {
  action: "none" | "open" | "extractHere" | "extractSmart" | "extractFolder" | "extractTo" | "compress" | "compressTo";
  paths: string[];
  standalone: boolean; // launched just for this job from Explorer: the window may close itself when done
}
```

## Commands

| Command | Args | Returns |
|---|---|---|
| `openArchive` | `{ path, password? }` | `OpenedArchive` (archives with hidden names are first tried with the saved passwords) |
| `closeArchive` | `{ id }` | — |
| `setPassword` | `{ id, password }` | `OpenedArchive` (refreshed) |
| `reloadArchive` | `{ id }` | `OpenedArchive` |
| `extract` | `{ id, options: ExtractOptions, deleteAfter?: boolean }` | `jobId: number` (deleteAfter: remove the archive and its volumes after a clean, complete extraction of everything; the archive is then closed) |
| `extractFiles` | `{ paths: string[], dest: string \| null, smart: boolean, folder?: boolean, saveSpace?: boolean }` | `jobId` — batch: each archive into its own folder (smart, or always with `folder`, as WinRAR's "Extract to \"name\\\"") or all into `dest`; result `BatchItem[]` |
| `spaceCheck` | `{ id, options: ExtractOptions }` | `SpaceCheck` — room needed and free, FAT32 limits, and whether `saveSpace` works (else `saveSpaceReason`: selection, otherDisk, readOnly, format, solid, singleVolume, layout, noJournal) |
| `spaceCheckFile` | `{ path, dest, smart, folder? }` | `SpaceCheck` for an archive that isn't open |
| `pendingJobs` | — | `PendingJob[]` — jobs that stopped before their end (crash, power cut, full disk, paused) |
| `resumeJob` | `{ id: string, password: string \| null }` | `jobId` — continues it; result `JobOutcome` |
| `discardJob` | `{ id: string }` | `jobId` — settles it without continuing, losing nothing |
| `folderDestination` | `{ path }` | `string` — the folder named after the archive, next to it |
| `scanArchive` | `{ id }` | `jobId` — extracts to temp and scans with Microsoft Defender; result `ScanReport` |
| `findInArchives` | `{ root, pattern, recursive }` | `jobId` — search names inside every archive under a folder; result `FindReport` |
| `extractToTemp` | `{ id, paths: string[] }` | `string[]` — temp copies of entries, for opening a nested archive with `openArchive` (and drag-out where `dragOut` is unsupported) |
| `dragOut` | `{ id, paths: string[] }` | `boolean` (dropped) — Windows: starts the OLE drag at once; the files are extracted at the drop by a job announced with `app://drag-job` (`{ jobId, name }`, sent to the calling window). Rejects `passwordRequired` (ask first, then drag again) or `unsupported` (other systems: `extractToTemp` + `startDrag`) |
| `writeTextFile` | `{ path, contents }` | — (save a listing report) |
| `savedPasswords` | — | `{ supported: boolean, passwords: string[] }` (Windows Credential Manager) |
| `setSavedPasswords` | `{ passwords: string[] }` | same |
| `trySavedPasswords` | `{ id }` | `OpenedArchive \| null` — tries every saved password; call it before showing the password dialog |
| `smartDestination` | `{ id, parent }` | `string` |
| `testArchive` | `{ id }` | `jobId` |
| `createArchive` | `{ options: CreateOptions }` | `jobId` |
| `suggestOutput` | `{ sources, format }` | `string` |
| `editArchive` | `{ id, ops: EditOp[], password? }` | `jobId` (result: `OpenedArchive`) |
| `convertArchive` | `{ id, options: CreateOptions }` | `jobId` (`options.sources` ignored) |
| `repairArchive` | `{ path, output?, keepDamaged }` | `jobId` |
| `previewEntry` | `{ id, index }` | `Preview` |
| `openEntry` | `{ id, index }` | — (extracts to temp and opens with the default app) |
| `hashFiles` | `{ paths }` | `jobId` (result: `HashResult[]`) |
| `benchmark` | `{ seconds? }` | `jobId` (result: `BenchResult`) |
| `splitFile` | `{ path, size }` | `jobId` |
| `joinFiles` | `{ path }` | `jobId` |
| `cancelJob` | `{ jobId }` | — |
| `answerConflict` | `{ jobId, choice, applyToAll }` | — |
| `getSettings` / `setSettings` | `{ settings }` | `Settings` |
| `startupRequest` | — | `StartupRequest` (consumed once) |
| `recentArchives` | — | `{ path, openedAt, size, format }[]` |
| `clearRecent` | — | — |
| `revealPath` | `{ path }` | — (shows it in Explorer/Finder) |
| `openPath` | `{ path }` | — |
| `showFolder` | `{ path }` | — — brings up the Explorer window that already shows the folder, or selects it in the window showing its parent; opens a new window only if none |
| `shellIntegration` | — | `{ supported, contextMenu, associations: Format[], defaults: Format[] }` — `defaults`: what Windows really opens with Astra Zip |
| `setShellIntegration` | `{ contextMenu, associations }` | same |
| `makeDefaultApp` | — | `{ status, openedSettings }` — registers every archive format (not ISO); opens Windows' Settings when it must be confirmed there |
| `systemInfo` | — | `{ os: "windows"|"macos"|"linux", threads, version, mica: boolean, home, desktop, downloads, documents }` (folders are absolute paths or null) |
| `pathInfo` | `{ paths }` | `{ path, name, isDir, size, isArchive }[]` |

```ts
interface BatchItem { archive: string; dest: string | null; files: number; error: AzError | null }
interface ScanReport { available: boolean; clean: boolean; threats: string[]; files: number }
interface FindReport { found: { archive: string; path: string; size: number; modified: number | null }[]; archivesSearched: number; skipped: string[] }
interface HashResult { path: string; size: number; crc32: string; sha256: string; blake3: string; error: string | null }
interface BenchResult { threads: number; rows: { codec: string; level: string; compressMBs: number; decompressMBs: number; ratio: number }[] }
```

Space and resuming: `ExtractOptions.saveSpace` uses the archive up while extracting (it is deleted at the end; `ExtractReport.archiveRemoved`, `freedBytes`). `CreateOptions.moveFiles` (ZIP) deletes each original once it is safely in the archive (`CreateReport.movedFiles`, `warnings`). New error kinds: `paused` and `diskFull` (the job was kept: see `pendingJobs`), `noSpace` (with `needed`, `free`), `fileTooLarge` (FAT32).

## Events

| Event | Payload |
|---|---|
| `job://progress` | `{ jobId, progress: ProgressSnapshot }` (≈10/s) |
| `job://done` | `{ jobId, result: any }` (ExtractReport, CreateReport, TestReport, RepairReport, …) |
| `job://error` | `{ jobId, error: AzError }` |
| `job://conflict` | `{ jobId, conflict: Conflict }` → answer with `answerConflict` |
| `app://open` | `StartupRequest` (a second launch, e.g. double-click while open) |
| `app://drop` | `{ paths: string[] }` (files dropped on the window) |
| `app://drag-enter` | `{ paths: string[] }` (files dragged over the window) |
| `app://drag-leave` | `{}` |

The window theme (and so the Mica tint) follows the app theme: call
`getCurrentWindow().setTheme("light" | "dark" | null)` when it changes.

```ts
interface ExtractReport { files: number; dirs: number; bytes: number; skipped: number; warnings: string[]; dest: string; elapsedMs: number }
interface TestReport { ok: number; bytes: number; failed: { path: string; error: string }[]; elapsedMs: number }
interface CreateReport { output: string; volumes: string[]; files: number; inputBytes: number; outputBytes: number; elapsedMs: number }
interface RepairReport { recovered: number; damaged: string[]; usedCentralDirectory: boolean; output: string }
```

## Windows

- `main`: the app window, created on demand (`"create": false`); an app launched only for an Explorer job never creates it.
- `mini-N`: a small window (440×210) for one Explorer job (`extractHere`, `extractSmart`, `extractFolder`, `compressTo`). `startupRequest` returns that window's own job. `app://open` goes only to `main`; `job://*` events reach every window (each tracks its own ids). The UI knows which it is from `windowLabel`.
