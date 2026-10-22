// Builds a folder tree from the flat entry list of an archive.
// Archives often have no explicit entries for folders, so missing folders are synthesised.
import type { Entry } from '../api/types';

export interface Node {
  /** full archive path, "" for the root */
  path: string;
  name: string;
  isDir: boolean;
  /** the engine entry, null for synthesised folders and the root */
  entry: Entry | null;
  /** files: own size; folders: sum of descendants */
  size: number;
  /** null when any descendant has an unknown packed size */
  packed: number | null;
  modified: number | null;
  encrypted: boolean;
  /** number of files below (recursive); 0 for files */
  fileCount: number;
  children: Node[];
  parent: Node | null;
}

export interface Tree {
  root: Node;
  byPath: Map<string, Node>;
}

export function normalizePath(p: string): string {
  return p
    .replace(/\\/g, '/')
    .split('/')
    .filter((s) => s !== '' && s !== '.')
    .join('/');
}

export function basename(p: string): string {
  const n = normalizePath(p);
  const i = n.lastIndexOf('/');
  return i < 0 ? n : n.slice(i + 1);
}

export function dirname(p: string): string {
  const n = normalizePath(p);
  const i = n.lastIndexOf('/');
  return i < 0 ? '' : n.slice(0, i);
}

export function joinPath(dir: string, name: string): string {
  return dir ? `${dir}/${name}` : name;
}

/** Breadcrumb segments of an archive folder: [{name, path}] (root not included). */
export function segments(path: string): { name: string; path: string }[] {
  const parts = normalizePath(path).split('/').filter(Boolean);
  return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
}

/** Extension in lower case without the dot, handling ".tar.gz" style double extensions. */
export function extension(name: string): string {
  const lower = name.toLowerCase();
  const m = lower.match(/\.(tar\.(gz|xz|bz2|zst|z|lz))$/);
  if (m) return m[1];
  const i = lower.lastIndexOf('.');
  return i <= 0 ? '' : lower.slice(i + 1);
}

function makeNode(path: string, isDir: boolean, parent: Node | null, entry: Entry | null): Node {
  return {
    path,
    name: basename(path),
    isDir,
    entry,
    size: 0,
    packed: 0,
    modified: null,
    encrypted: false,
    fileCount: 0,
    children: [],
    parent,
  };
}

export function buildTree(entries: Entry[], opts: { showHidden?: boolean } = {}): Tree {
  const root = makeNode('', true, null, null);
  const byPath = new Map<string, Node>([['', root]]);
  const showHidden = opts.showHidden ?? true;

  const ensureDir = (path: string): Node => {
    const existing = byPath.get(path);
    if (existing) {
      if (!existing.isDir) {
        // A file and a folder share a path (malformed archive): promote to folder, keep the entry.
        existing.isDir = true;
      }
      return existing;
    }
    const parent = ensureDir(dirname(path));
    const node = makeNode(path, true, parent, null);
    parent.children.push(node);
    byPath.set(path, node);
    return node;
  };

  for (const e of entries) {
    const path = normalizePath(e.path);
    if (!path) continue;
    if (!showHidden && path.split('/').some((s) => s.startsWith('.') || s === '__MACOSX')) continue;
    if (e.isDir) {
      const n = ensureDir(path);
      n.entry = e;
      n.modified = e.modified;
      continue;
    }
    const existing = byPath.get(path);
    if (existing) {
      // duplicate path: keep the later entry (as extraction would)
      existing.entry = e;
      existing.size = e.size;
      existing.packed = e.packed;
      existing.modified = e.modified;
      existing.encrypted = e.encrypted;
      continue;
    }
    const parent = ensureDir(dirname(path));
    const node = makeNode(path, false, parent, e);
    node.size = e.size;
    node.packed = e.packed;
    node.modified = e.modified;
    node.encrypted = e.encrypted;
    parent.children.push(node);
    byPath.set(path, node);
  }

  // aggregate sizes bottom-up
  const aggregate = (n: Node): void => {
    if (!n.isDir) return;
    let size = 0;
    let packed: number | null = 0;
    let files = 0;
    let modified = n.entry?.modified ?? null;
    let encrypted = false;
    for (const c of n.children) {
      aggregate(c);
      size += c.size;
      packed = packed === null || c.packed === null ? null : packed + c.packed;
      files += c.isDir ? c.fileCount : 1;
      if (c.modified !== null && (modified === null || c.modified > modified)) modified = c.modified;
      encrypted ||= c.encrypted;
    }
    n.size = size;
    n.packed = packed;
    n.fileCount = files;
    n.modified = modified;
    n.encrypted = encrypted;
  };
  aggregate(root);
  sortChildren(root, 'name', true);
  return { root, byPath };
}

export type SortKey = 'name' | 'size' | 'packed' | 'ratio' | 'kind' | 'modified' | 'method';

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function compareNodes(a: Node, b: Node, key: SortKey, asc: boolean, kindOf?: (n: Node) => string): number {
  // folders first, always (Finder default)
  if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
  let r = 0;
  switch (key) {
    case 'name':
      r = collator.compare(a.name, b.name);
      break;
    case 'size':
      r = a.size - b.size;
      break;
    case 'packed':
      r = (a.packed ?? -1) - (b.packed ?? -1);
      break;
    case 'ratio': {
      const ra = a.packed === null || a.size === 0 ? 2 : a.packed / a.size;
      const rb = b.packed === null || b.size === 0 ? 2 : b.packed / b.size;
      r = ra - rb;
      break;
    }
    case 'kind':
      r = kindOf ? collator.compare(kindOf(a), kindOf(b)) : collator.compare(extension(a.name), extension(b.name));
      break;
    case 'modified':
      r = (a.modified ?? 0) - (b.modified ?? 0);
      break;
    case 'method':
      r = collator.compare(a.entry?.method ?? '', b.entry?.method ?? '');
      break;
  }
  if (r === 0 && key !== 'name') r = collator.compare(a.name, b.name);
  return asc ? r : -r;
}

export function sortChildren(n: Node, key: SortKey, asc: boolean): void {
  n.children.sort((a, b) => compareNodes(a, b, key, asc));
  for (const c of n.children) if (c.isDir) sortChildren(c, key, asc);
}

/** All descendant nodes (depth first), excluding `n` itself. */
export function* walk(n: Node): Generator<Node> {
  for (const c of n.children) {
    yield c;
    if (c.isDir) yield* walk(c);
  }
}

/** Case/accent-insensitive substring search on names. */
export function searchNodes(start: Node, query: string, recursive: boolean): Node[] {
  const q = fold(query.trim());
  if (!q) return start.children;
  const src = recursive ? walk(start) : start.children[Symbol.iterator]();
  const out: Node[] = [];
  for (const n of src) if (fold(n.name).includes(q)) out.push(n);
  return out;
}

export function fold(s: string): string {
  return s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
}

/** Collapses a selection so that no path is inside another selected folder. */
export function minimalSelection(paths: string[]): string[] {
  const sorted = [...new Set(paths.map(normalizePath))].sort();
  const out: string[] = [];
  for (const p of sorted) {
    if (!out.some((o) => p === o || p.startsWith(o + '/'))) out.push(p);
  }
  return out;
}

/** Name for a new item that does not collide with siblings: "Carpeta nueva", "Carpeta nueva 2"… */
export function uniqueName(base: string, siblings: Iterable<string>): string {
  const set = new Set([...siblings].map((s) => s.toLowerCase()));
  if (!set.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) {
    const c = `${base} ${i}`;
    if (!set.has(c.toLowerCase())) return c;
  }
}

/** Valid single path component for rename / new folder. */
export function isValidName(name: string): boolean {
  const n = name.trim();
  if (!n || n === '.' || n === '..') return false;
  return !/[\\/:*?"<>|\u0000-\u001f]/.test(n);
}

/** Native path helpers (host file system). Works with both "\" and "/". */
export function hostDirname(p: string): string {
  const i = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
  if (i < 0) return '';
  if (i === 0) return p.slice(0, 1);
  if (i === 2 && p[1] === ':') return p.slice(0, 3);
  return p.slice(0, i);
}

export function hostBasename(p: string): string {
  const t = p.replace(/[\\/]+$/, '');
  const i = Math.max(t.lastIndexOf('/'), t.lastIndexOf('\\'));
  return i < 0 ? t : t.slice(i + 1);
}

export function hostSep(p: string): string {
  return p.includes('\\') && !p.includes('/') ? '\\' : '/';
}

export function hostJoin(dir: string, name: string): string {
  if (!dir) return name;
  const sep = hostSep(dir);
  return dir.endsWith('/') || dir.endsWith('\\') ? dir + name : dir + sep + name;
}

/** "Fotos 2024.tar.gz" → "Fotos 2024" */
export function stripArchiveExt(name: string): string {
  const m = name.match(/^(.*?)(\.(tar\.(gz|xz|bz2|zst)|tgz|txz|tbz2|zip|7z|rar|tar|gz|xz|bz2|zst))$/i);
  return m && m[1] ? m[1] : name;
}
