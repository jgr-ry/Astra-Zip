<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import RatioBar from '../controls/RatioBar.svelte';
  import RenameField from './RenameField.svelte';
  import { archive, type ColumnDef } from '../../stores/archive.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { kindOfName } from '../../util/filetypes';
  import { extension, type Node } from '../../util/tree';
  import { ratio } from '../../util/format';
  import { kindLabel } from './kindLabel';
  import { activate, armDragOut, contextMenuFor } from './browserActions';
  import { marqueeAllowed, startMarquee, type Rect } from './marquee';
  import type { SortKey } from '../../util/tree';

  let { onfocusitem }: { onfocusitem?: () => void } = $props();

  const ROW = 24;
  let scroller: HTMLDivElement;
  let scrollTop = $state(0);
  let viewH = $state(400);

  const items = $derived(archive.items);
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 8));
  const end = $derived(Math.min(items.length, Math.ceil((scrollTop + viewH) / ROW) + 8));
  const visible = $derived(items.slice(start, end));
  const showParentHint = $derived(archive.searching && archive.scope === 'archive');

  const totalWidth = $derived(archive.columns.reduce((s, c) => s + c.width, 0) + 20);
  const template = $derived(archive.columns.map((c) => (c.key === 'name' ? `minmax(${c.width}px, 1fr)` : `${c.width}px`)).join(' '));

  const HEAD: Record<ColumnDef['key'], () => string> = {
    name: () => t('browser.col.name'),
    size: () => t('browser.col.size'),
    packed: () => t('browser.col.packed'),
    ratio: () => t('browser.col.ratio'),
    kind: () => t('browser.col.kind'),
    modified: () => t('browser.col.modified'),
    method: () => t('browser.col.method'),
    lock: () => t('browser.col.encrypted'),
  };
  const RIGHT = new Set(['size', 'packed']);

  // keep the focused row visible
  $effect(() => {
    const f = archive.focusPath;
    if (!f || !scroller) return;
    const i = items.findIndex((n) => n.path === f);
    if (i < 0) return;
    const top = i * ROW;
    const head = 26;
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (top + ROW > scroller.scrollTop + scroller.clientHeight - head) scroller.scrollTop = top + ROW - scroller.clientHeight + head;
  });

  function click(e: MouseEvent, n: Node) {
    const mode = e.shiftKey ? 'range' : e.ctrlKey || e.metaKey ? 'toggle' : 'single';
    if (mode === 'single' && archive.selection.has(n.path) && archive.selection.size === 1 && archive.canEdit && !n.isDir) {
      // slow second click on a selected item → rename (Finder behaviour), with a delay so double-click wins
      clearTimeout(renameTimer);
      renameTimer = setTimeout(() => {
        if (archive.selection.has(n.path) && archive.selection.size === 1) archive.renaming = n.path;
      }, 650);
      return;
    }
    archive.select(n.path, mode);
    onfocusitem?.();
  }
  let renameTimer: ReturnType<typeof setTimeout>;

  function dbl(n: Node) {
    clearTimeout(renameTimer);
    activate(n);
  }

  function ctx(e: MouseEvent, n: Node | null) {
    e.preventDefault();
    if (n && !archive.selection.has(n.path)) archive.select(n.path, 'single');
    if (!n) archive.clearSelection();
    contextMenuFor(n ? archive.selectedNodes : [], e.clientX, e.clientY);
  }

  // column resize
  function startResize(e: PointerEvent, i: number) {
    e.preventDefault();
    e.stopPropagation();
    const col = archive.columns[i];
    const x0 = e.clientX;
    const w0 = col.width;
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      archive.columns[i].width = Math.max(col.min, Math.round(w0 + ev.clientX - x0));
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
      archive.savePrefs();
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
  }

  function sortBy(k: ColumnDef['key']) {
    if (k === 'lock') return;
    archive.setSort(k as SortKey);
  }

  const selectedIdx = $derived(new Set(items.map((n, i) => (archive.selection.has(n.path) ? i : -1)).filter((i) => i >= 0)));

  // ───── rubber-band selection ─────
  let body: HTMLDivElement;
  let band = $state<Rect | null>(null);

  function rowsUnder(r: Rect): string[] {
    const top = (body.offsetParent as HTMLElement | null)?.offsetTop ?? 0;
    const y0 = top + body.offsetTop;
    const first = Math.max(0, Math.floor((r.y - y0) / ROW));
    const last = Math.min(items.length - 1, Math.floor((r.y + r.h - y0) / ROW));
    const out: string[] = [];
    for (let i = first; i <= last; i++) out.push(items[i].path);
    return out;
  }

  function marquee(e: PointerEvent, onEmpty: boolean) {
    if (!marqueeAllowed(e)) return;
    startMarquee(e, { scroller, hits: rowsUnder, show: (r) => (band = r) }, onEmpty);
  }

  /**
   * On a row: a selected row, or the name and icon of any row, drags the files
   * out; the rest of an unselected row starts a selection rectangle (Explorer).
   */
  function rowDown(e: PointerEvent, n: Node) {
    const onName = (e.target as Element).closest('.name, .arc-icon, .file-icon');
    if (onName || archive.selection.has(n.path)) armDragOut(e, n);
    else marquee(e, false);
  }

  /** Empty space below or around the rows (not the header, not the scrollbars). */
  function listDown(e: PointerEvent) {
    const target = e.target as Element;
    if (target.closest('.tr, .head')) return;
    const b = scroller.getBoundingClientRect();
    if (e.clientX - b.left >= scroller.clientWidth || e.clientY - b.top >= scroller.clientHeight) return;
    marquee(e, true);
  }
</script>

<div
  class="list"
  bind:this={scroller}
  bind:clientHeight={viewH}
  onscroll={() => (scrollTop = scroller.scrollTop)}
  oncontextmenu={(e) => ctx(e, null)}
  onpointerdown={listDown}
  role="presentation"
>
  <div class="inner" style:min-width="{totalWidth}px">
    <div class="head" role="row" style:grid-template-columns={template}>
      {#each archive.columns as c, i (c.key)}
        <div
          class="th"
          class:right={RIGHT.has(c.key)}
          class:sorted={archive.sortKey === c.key}
          role="columnheader"
          aria-sort={archive.sortKey === c.key ? (archive.sortAsc ? 'ascending' : 'descending') : 'none'}
        >
          {#if c.key === 'lock'}
            <span class="th-btn lock" title={HEAD.lock()}><Icon name="lock" size={12} stroke={1.6} /></span>
          {:else}
            <button type="button" class="th-btn" onclick={() => sortBy(c.key)}>
              <span class="truncate">{HEAD[c.key]()}</span>
              {#if archive.sortKey === c.key}
                <Icon name={archive.sortAsc ? 'up' : 'down'} size={10} stroke={2.2} />
              {/if}
            </button>
          {/if}
          {#if i < archive.columns.length - 1}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <span class="grip" onpointerdown={(e) => startResize(e, i)}></span>
          {/if}
        </div>
      {/each}
    </div>

    <div class="body" role="rowgroup" bind:this={body} style:height="{items.length * ROW}px">
      {#each visible as n, k (n.path)}
        {@const i = start + k}
        {@const sel = selectedIdx.has(i)}
        {@const kind = kindOfName(n.name, n.isDir)}
        <div
          class="tr"
          class:zebra={i % 2 === 1}
          class:selected={sel}
          class:join-top={sel && selectedIdx.has(i - 1)}
          class:join-bottom={sel && selectedIdx.has(i + 1)}
          class:focused={archive.focusPath === n.path}
          style:top="{i * ROW}px"
          style:grid-template-columns={template}
          role="row"
          aria-selected={sel}
          aria-rowindex={i + 1}
          tabindex="-1"
          onkeydown={undefined}
          onclick={(e) => click(e, n)}
          onpointerdown={(e) => rowDown(e, n)}
          ondragstart={(e) => e.preventDefault()}
          ondblclick={() => dbl(n)}
          oncontextmenu={(e) => {
            e.stopPropagation();
            ctx(e, n);
          }}
          data-path={n.path}
        >
          {#each archive.columns as c (c.key)}
            <div class="td {c.key}" class:right={RIGHT.has(c.key)} role="gridcell">
              {#if c.key === 'name'}
                <FileIcon {kind} size={17} ext={extension(n.name)} />
                {#if archive.renaming === n.path}
                  <RenameField node={n} />
                {:else}
                  <span class="truncate name">{n.name}</span>
                  {#if showParentHint && n.parent && n.parent.path}
                    <span class="parent truncate">{t('browser.inFolder', { folder: n.parent.path })}</span>
                  {/if}
                {/if}
              {:else if c.key === 'size'}
                <span class="tnum">{n.isDir ? (n.fileCount ? i18n.size(n.size) : '—') : i18n.size(n.size)}</span>
              {:else if c.key === 'packed'}
                <span class="tnum">{n.packed === null || (n.isDir && !n.fileCount) ? '—' : i18n.size(n.packed)}</span>
              {:else if c.key === 'ratio'}
                <RatioBar fraction={n.isDir && !n.fileCount ? null : ratio(n.size, n.packed)} />
              {:else if c.key === 'kind'}
                <span class="truncate">{kindLabel(n)}</span>
              {:else if c.key === 'modified'}
                <span class="truncate tnum">{i18n.date(n.modified)}</span>
              {:else if c.key === 'method'}
                <span class="truncate">{n.entry?.method ?? (n.isDir ? '' : '—')}</span>
              {:else if c.key === 'lock'}
                {#if n.encrypted}
                  <span class="lockic" title={t('browser.encrypted')}><Icon name="lockFill" size={13} label={t('browser.encrypted')} /></span>
                {/if}
              {/if}
            </div>
          {/each}
        </div>
      {/each}
    </div>
  </div>
  {#if band}
    <div class="band" style:left="{band.x}px" style:top="{band.y}px" style:width="{band.w}px" style:height="{band.h}px"></div>
  {/if}
</div>

<style>
  .band {
    position: absolute;
    z-index: 3;
    pointer-events: none;
    border: 1px solid var(--accent);
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    /* a light inner line keeps it visible over already-selected rows */
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.55);
  }
  .list {
    position: relative;
    flex: 1;
    overflow: auto;
    outline: none;
    min-height: 0;
  }
  .inner {
    position: relative;
    padding: 0 10px 10px;
  }
  .head {
    position: sticky;
    top: 0;
    z-index: 2;
    display: grid;
    height: 26px;
    margin: 0 -10px 4px;
    padding: 0 10px;
    background: color-mix(in srgb, var(--bg-content) 82%, transparent);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep-strong);
  }
  .th {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .th + .th::before {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1px;
    background: var(--sep);
  }
  .th-btn {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    height: 100%;
    padding: 0 8px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 500;
    text-align: left;
    min-width: 0;
  }
  .th.right .th-btn {
    justify-content: flex-end;
  }
  .th.sorted .th-btn {
    color: var(--text);
    font-weight: 600;
  }
  .th-btn:hover {
    color: var(--text);
  }
  .th-btn.lock {
    justify-content: center;
    padding: 0;
  }
  .grip {
    position: absolute;
    right: -4px;
    top: 0;
    bottom: 0;
    width: 8px;
    z-index: 1;
    cursor: col-resize;
  }

  .body {
    position: relative;
  }
  .tr {
    position: absolute;
    left: 0;
    right: 0;
    display: grid;
    align-items: center;
    height: 24px;
    border-radius: 6px;
    font-size: var(--fs);
    color: var(--text);
  }
  .tr.zebra {
    background: var(--zebra);
  }
  .tr.selected {
    background: var(--sel-inactive);
  }
  :global(.browser-pane:focus-within) .tr.selected {
    background: var(--accent-sel);
    color: #fff;
  }
  .tr.join-top {
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .tr.join-bottom {
    border-bottom-left-radius: 0;
    border-bottom-right-radius: 0;
  }
  .td {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 8px;
    min-width: 0;
    color: var(--text-2);
    font-size: var(--fs);
  }
  .td.name {
    color: inherit;
    padding-left: 7px;
  }
  .td.right {
    justify-content: flex-end;
  }
  .td.lock {
    justify-content: center;
    padding: 0;
  }
  :global(.browser-pane:focus-within) .tr.selected .td {
    color: rgba(255, 255, 255, 0.85);
  }
  :global(.browser-pane:focus-within) .tr.selected .td.name {
    color: #fff;
  }
  .parent {
    flex: 0 1 auto;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .lockic {
    color: #d39a00;
    display: grid;
  }
  :global(.browser-pane:focus-within) .tr.selected .lockic {
    color: #fff;
  }
</style>
