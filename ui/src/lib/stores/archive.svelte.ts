// The open archive: entries → tree, navigation history, selection, sorting and search.
import type { AzError, OpenedArchive } from '../api';
import { buildTree, compareNodes, searchNodes, type Node, type SortKey, type Tree } from '../util/tree';
import { kindOfName } from '../util/filetypes';

export type ViewMode = 'list' | 'grid';
export type SearchScope = 'folder' | 'archive';

export interface ColumnDef {
  key: SortKey | 'lock';
  width: number;
  min: number;
}

const DEFAULT_COLUMNS: ColumnDef[] = [
  { key: 'name', width: 300, min: 140 },
  { key: 'size', width: 84, min: 60 },
  { key: 'packed', width: 92, min: 60 },
  { key: 'ratio', width: 82, min: 64 },
  { key: 'kind', width: 132, min: 70 },
  { key: 'modified', width: 150, min: 90 },
  { key: 'method', width: 86, min: 60 },
  { key: 'lock', width: 30, min: 30 },
];

function loadPrefs(): { view: ViewMode; columns: ColumnDef[] } {
  try {
    const raw = localStorage.getItem('astra-zip.browser');
    if (raw) {
      const p = JSON.parse(raw);
      const widths: Record<string, number> = p.widths ?? {};
      return {
        view: p.view === 'grid' ? 'grid' : 'list',
        columns: DEFAULT_COLUMNS.map((c) => ({ ...c, width: Math.max(c.min, widths[c.key] ?? c.width) })),
      };
    }
  } catch {
    /* storage blocked */
  }
  return { view: 'list', columns: DEFAULT_COLUMNS.map((c) => ({ ...c })) };
}

/** A parent archive kept open while browsing an archive nested inside it. */
export interface ParentArchive {
  opened: OpenedArchive;
  password: string | null;
  folder: string;
  /** path of the nested archive inside the parent */
  childPath: string;
}

class ArchiveStore {
  opened = $state.raw<OpenedArchive | null>(null);
  /** chain of parent archives, outermost first (archives inside archives) */
  parents = $state.raw<ParentArchive[]>([]);
  tree = $state.raw<Tree | null>(null);
  loading = $state<string | null>(null);
  error = $state<{ path: string; error: AzError } | null>(null);
  /** password the archive was unlocked with (kept for edit ops) */
  password = $state<string | null>(null);

  folder = $state('');
  #back = $state<string[]>([]);
  #fwd = $state<string[]>([]);

  selection = $state<Set<string>>(new Set());
  anchor = $state<string | null>(null);
  focusPath = $state<string | null>(null);
  renaming = $state<string | null>(null);

  sortKey = $state<SortKey>('name');
  sortAsc = $state(true);
  query = $state('');
  scope = $state<SearchScope>('folder');

  view = $state<ViewMode>('list');
  columns = $state<ColumnDef[]>(DEFAULT_COLUMNS);

  /** current folder node */
  current = $derived.by(() => this.tree?.byPath.get(this.folder) ?? this.tree?.root ?? null);

  /** items shown in the browser (sorted, filtered) */
  items = $derived.by<Node[]>(() => {
    const cur = this.current;
    if (!cur) return [];
    const searching = this.query.trim() !== '';
    const list = searching ? searchNodes(this.scope === 'archive' ? this.tree!.root : cur, this.query, this.scope === 'archive') : cur.children;
    const key = this.sortKey;
    const asc = this.sortAsc;
    return [...list].sort((a, b) => compareNodes(a, b, key, asc, (n) => kindOfName(n.name, n.isDir)));
  });

  searching = $derived(this.query.trim() !== '');
  canBack = $derived(this.#back.length > 0);
  canForward = $derived(this.#fwd.length > 0);
  canEdit = $derived(this.opened?.canEdit ?? false);

  constructor() {
    const p = loadPrefs();
    this.view = p.view;
    this.columns = p.columns;
  }

  savePrefs() {
    try {
      localStorage.setItem(
        'astra-zip.browser',
        JSON.stringify({ view: this.view, widths: Object.fromEntries(this.columns.map((c) => [c.key, c.width])) }),
      );
    } catch {
      /* storage blocked */
    }
  }

  setOpened(a: OpenedArchive, showHidden: boolean, keepLocation = false) {
    const folder = this.folder;
    this.opened = a;
    this.tree = buildTree(a.entries, { showHidden });
    this.error = null;
    if (keepLocation && this.tree.byPath.get(folder)?.isDir) {
      // keep folder, drop selections that vanished
      const sel = new Set([...this.selection].filter((p) => this.tree!.byPath.has(p)));
      this.selection = sel;
    } else {
      this.folder = '';
      this.#back = [];
      this.#fwd = [];
      this.selection = new Set();
      this.query = '';
      this.anchor = null;
      this.focusPath = null;
    }
  }

  rebuild(showHidden: boolean) {
    if (this.opened) this.setOpened(this.opened, showHidden, true);
  }

  /** Opens `child` as an archive nested in the current one, keeping the current one as parent. */
  pushNested(child: OpenedArchive, childPath: string, showHidden: boolean) {
    if (!this.opened) return;
    this.parents = [...this.parents, { opened: this.opened, password: this.password, folder: this.folder, childPath }];
    this.password = null;
    this.setOpened(child, showHidden);
  }

  /** Returns to the parent archive; returns the child that was closed. */
  popNested(showHidden: boolean): OpenedArchive | null {
    const parent = this.parents.at(-1);
    if (!parent) return null;
    const child = this.opened;
    this.parents = this.parents.slice(0, -1);
    this.setOpened(parent.opened, showHidden);
    this.password = parent.password;
    if (this.tree?.byPath.get(parent.folder)?.isDir) {
      this.folder = parent.folder;
      this.selection = new Set([parent.childPath]);
      this.focusPath = parent.childPath;
      this.anchor = parent.childPath;
    }
    return child;
  }

  clear() {
    this.parents = [];
    this.opened = null;
    this.tree = null;
    this.folder = '';
    this.selection = new Set();
    this.query = '';
    this.password = null;
    this.#back = [];
    this.#fwd = [];
  }

  navigate(path: string, opts: { focus?: string } = {}) {
    if (!this.tree?.byPath.get(path)?.isDir) return;
    if (path !== this.folder) {
      this.#back = [...this.#back, this.folder];
      this.#fwd = [];
    }
    this.#go(path, opts.focus);
  }

  #go(path: string, focus?: string) {
    this.folder = path;
    this.query = '';
    this.renaming = null;
    this.selection = focus ? new Set([focus]) : new Set();
    this.anchor = focus ?? null;
    this.focusPath = focus ?? null;
  }

  back() {
    const prev = this.#back.at(-1);
    if (prev === undefined) return;
    this.#back = this.#back.slice(0, -1);
    this.#fwd = [...this.#fwd, this.folder];
    this.#go(prev, this.folder);
  }

  forward() {
    const next = this.#fwd.at(-1);
    if (next === undefined) return;
    this.#fwd = this.#fwd.slice(0, -1);
    this.#back = [...this.#back, this.folder];
    this.#go(next);
  }

  up() {
    const cur = this.current;
    if (!cur?.parent) return;
    const from = this.folder;
    this.navigate(cur.parent.path, { focus: from });
  }

  // ───── selection ─────
  select(path: string, mode: 'single' | 'toggle' | 'range') {
    const items = this.items;
    if (mode === 'single') {
      this.selection = new Set([path]);
      this.anchor = path;
    } else if (mode === 'toggle') {
      const s = new Set(this.selection);
      if (s.has(path)) s.delete(path);
      else s.add(path);
      this.selection = s;
      this.anchor = path;
    } else {
      const a = items.findIndex((n) => n.path === (this.anchor ?? path));
      const b = items.findIndex((n) => n.path === path);
      if (a < 0 || b < 0) {
        this.selection = new Set([path]);
      } else {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        this.selection = new Set(items.slice(lo, hi + 1).map((n) => n.path));
      }
    }
    this.focusPath = path;
  }

  selectAll() {
    this.selection = new Set(this.items.map((n) => n.path));
  }

  clearSelection() {
    this.selection = new Set();
  }

  /** Moves the keyboard focus by `delta` rows (grid passes the column count). */
  moveFocus(delta: number, extend: boolean) {
    const items = this.items;
    if (!items.length) return;
    const i = items.findIndex((n) => n.path === this.focusPath);
    const next = i < 0 ? (delta > 0 ? 0 : items.length - 1) : Math.max(0, Math.min(items.length - 1, i + delta));
    this.select(items[next].path, extend ? 'range' : 'single');
  }

  selectedNodes = $derived.by(() => {
    const t = this.tree;
    if (!t) return [] as Node[];
    return [...this.selection].map((p) => t.byPath.get(p)).filter((n): n is Node => !!n);
  });

  setSort(key: SortKey) {
    if (this.sortKey === key) this.sortAsc = !this.sortAsc;
    else {
      this.sortKey = key;
      this.sortAsc = key === 'name' || key === 'kind' || key === 'method';
    }
  }

  /** Flat list of files for Quick Look navigation (current items, files only). */
  quickLookList = $derived(this.items.filter((n) => !n.isDir));
}

export const archive = new ArchiveStore();
