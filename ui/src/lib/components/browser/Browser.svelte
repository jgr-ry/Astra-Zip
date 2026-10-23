<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import ListView from './ListView.svelte';
  import GridView from './GridView.svelte';
  import Inspector from './Inspector.svelte';
  import { archive, type ViewMode } from '../../stores/archive.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { menu, shortcut } from '../../stores/menu.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { extension, hostBasename, segments } from '../../util/tree';
  import { savings } from '../../util/format';
  import { archiveChain, backToParent, closeNested, pickAndAdd, testCurrent } from '../../stores/actions';
  import {
    createFolder,
    deleteSelection,
    moreMenu,
    openExtractSheet,
    openSelection,
    quickLook,
    readOnlyHint,
    startRename,
  } from './browserActions';
  import { fade } from 'svelte/transition';

  let searchInput = $state<HTMLInputElement>();
  let pane = $state<HTMLDivElement>();
  let gridCols = $state(1);

  const a = $derived(archive.opened);
  const chain = $derived(a ? archiveChain() : []);
  const nested = $derived(archive.parents.length > 0);
  const name = $derived(a ? (chain.at(-1) ?? hostBasename(a.info.path)) : '');
  const title = $derived(archive.folder ? archive.folder.split('/').pop()! : name || (archive.loading ?? ''));
  const ro = $derived(readOnlyHint());
  const hasSel = $derived(archive.selection.size > 0);

  const status = $derived.by(() => {
    const cur = archive.current;
    if (!cur) return '';
    const items = archive.items;
    if (archive.selection.size > 0) {
      const sel = archive.selectedNodes;
      const size = sel.reduce((s, n) => s + n.size, 0);
      return `${t('browser.statusSelected', { count: i18n.num(sel.length), total: i18n.num(items.length) })}, ${i18n.size(size)}`;
    }
    if (archive.searching) return t('browser.statusResults', { count: items.length });
    const sv = savings(cur.size, cur.packed);
    const base = t('browser.status', { items: t('common.items', { count: items.length }), size: i18n.size(cur.size) });
    return sv !== null && sv > 0.005 ? `${base} · ${t('browser.statusSavings', { percent: i18n.percent(sv) })}` : base;
  });

  function setView(v: ViewMode) {
    archive.view = v;
    archive.savePrefs();
  }

  function focusPane() {
    pane?.focus({ preventScroll: true });
  }

  function onkeydown(e: KeyboardEvent) {
    if (ui.modal || menu.current) return;
    const target = e.target as HTMLElement;
    const typing = target.tagName === 'INPUT' || target.tagName === 'TEXTAREA';
    const mod = e.ctrlKey || e.metaKey;

    if (mod && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      searchInput?.focus();
      searchInput?.select();
      return;
    }
    if (mod && e.key.toLowerCase() === 'i') {
      e.preventDefault();
      ui.inspector = !ui.inspector;
      return;
    }
    if (typing) {
      if (e.key === 'Escape' && target === searchInput) {
        archive.query = '';
        focusPane();
      } else if (e.key === 'ArrowDown' && target === searchInput) {
        e.preventDefault();
        focusPane();
        archive.moveFocus(1, false);
      }
      return;
    }
    if (archive.renaming) return;
    // A focused button, link or other control keeps its own keys (Enter and
    // Space press it); the file list's shortcuts are for the list itself.
    if (target.closest('button, a, [role="button"], [role="radio"], [role="menuitem"], [role="checkbox"], [role="switch"], select')) return;

    const step = archive.view === 'grid' ? gridCols : 1;
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        if (e.altKey && archive.selectedNodes.length === 1) openSelection();
        else archive.moveFocus(step, e.shiftKey);
        break;
      case 'ArrowUp':
        e.preventDefault();
        if (e.altKey) archive.up();
        else archive.moveFocus(-step, e.shiftKey);
        break;
      case 'ArrowRight':
        if (archive.view === 'grid') {
          e.preventDefault();
          archive.moveFocus(1, e.shiftKey);
        }
        break;
      case 'ArrowLeft':
        if (e.altKey) {
          e.preventDefault();
          archive.back();
        } else if (archive.view === 'grid') {
          e.preventDefault();
          archive.moveFocus(-1, e.shiftKey);
        }
        break;
      case 'Backspace':
        e.preventDefault();
        if (!archive.folder && nested) closeNested();
        else archive.up();
        break;
      case 'Enter':
        e.preventDefault();
        openSelection();
        break;
      case ' ':
        e.preventDefault();
        quickLook();
        break;
      case 'F2':
        e.preventDefault();
        startRename();
        break;
      case 'Delete':
        e.preventDefault();
        if (archive.canEdit) deleteSelection();
        break;
      case 'Escape':
        archive.clearSelection();
        break;
      case 'Home':
        e.preventDefault();
        archive.moveFocus(-1e9, e.shiftKey);
        break;
      case 'End':
        e.preventDefault();
        archive.moveFocus(1e9, e.shiftKey);
        break;
      default:
        if (mod && e.key.toLowerCase() === 'a') {
          e.preventDefault();
          archive.selectAll();
        } else if (mod && e.key === '[') {
          archive.back();
        } else if (mod && e.key === ']') {
          archive.forward();
        } else if (!mod && !e.altKey && e.key.length === 1 && /\S/.test(e.key)) {
          typeAhead(e.key);
        }
    }
  }

  // type-to-select, like Finder
  let typed = '';
  let typedTimer: ReturnType<typeof setTimeout>;
  function typeAhead(ch: string) {
    typed += ch.toLowerCase();
    clearTimeout(typedTimer);
    typedTimer = setTimeout(() => (typed = ''), 800);
    const hit = archive.items.find((n) => n.name.toLowerCase().startsWith(typed));
    if (hit) archive.select(hit.path, 'single');
  }

  // HTML5 drag & drop (browser mock; Tauri delivers app://drop instead)
  let dragDepth = $state(0);
  const dropActive = $derived(dragDepth > 0 || ui.dragging);
</script>

<svelte:window {onkeydown} />

<div class="browser">
  <TitleBar leading={!ui.sidebar}>
    <div class="nav">
      <button type="button" class="tb" disabled={!archive.canBack} onclick={() => archive.back()} title={t('common.back')} aria-label={t('common.back')}>
        <Icon name="back" size={18} stroke={1.8} />
      </button>
      <button type="button" class="tb" disabled={!archive.canForward} onclick={() => archive.forward()} title={t('common.forward')} aria-label={t('common.forward')}>
        <Icon name="forward" size={18} stroke={1.8} />
      </button>
    </div>
    <div class="title" data-tauri-drag-region>
      <h1 class="truncate" data-tauri-drag-region>{title}</h1>
      {#if nested}
        <nav class="chain" aria-label={t('sidebar.archive')}>
          {#each chain as c, i (i)}
            {#if i > 0}<Icon name="chevronRight" size={9} stroke={2.2} class="chain-sep" />{/if}
            {#if i < chain.length - 1}
              <button type="button" class="chain-link" title={t('browser.parentArchive', { name: c })} onclick={() => backToParent(i)}>
                <FileIcon kind="archive" size={12} ext={extension(c)} /><span class="truncate">{c}</span>
              </button>
            {:else}
              <span class="chain-cur"><FileIcon kind="archive" size={12} ext={extension(c)} /><span class="truncate">{c}</span></span>
              <button type="button" class="chain-close" title={t('browser.parentArchive', { name: chain[i - 1] })} aria-label={t('browser.parentArchive', { name: chain[i - 1] })} onclick={closeNested}>
                <Icon name="close" size={9} stroke={2.2} />
              </button>
            {/if}
          {/each}
        </nav>
      {:else if a && !archive.folder}
        <span class="sub truncate" data-tauri-drag-region>
          {i18n.size(a.info.archiveSize)}
          {#if ro}<span class="ro" title={ro}><Icon name="lock" size={10} stroke={1.8} />{t('browser.readOnlyBadge')}</span>{/if}
        </span>
      {/if}
    </div>

    <div class="tools">
      <Segmented
        label={t('browser.viewAs')}
        iconOnly
        size="sm"
        value={archive.view}
        onchange={setView}
        options={[
          { value: 'list', label: t('browser.viewList'), icon: 'list' },
          { value: 'grid', label: t('browser.viewGrid'), icon: 'grid' },
        ]}
      />
      <span class="divider"></span>
      <button type="button" class="tb" disabled={!archive.canEdit} title={ro ?? t('browser.add')} aria-label={t('browser.add')} onclick={pickAndAdd}>
        <Icon name="add" size={18} />
      </button>
      <button type="button" class="tb" disabled={!archive.canEdit} title={ro ?? t('browser.newFolder')} aria-label={t('browser.newFolder')} onclick={createFolder}>
        <Icon name="folderPlus" size={18} />
      </button>
      <button
        type="button"
        class="tb"
        disabled={!archive.canEdit || !hasSel}
        title={ro ?? t('browser.delete')}
        aria-label={t('browser.delete')}
        onclick={deleteSelection}
      >
        <Icon name="trash" size={18} />
      </button>
      <span class="divider"></span>
      <button type="button" class="tb" title={t('browser.test')} aria-label={t('browser.test')} onclick={testCurrent}>
        <Icon name="test" size={18} />
      </button>
      <button
        type="button"
        class="tb"
        aria-pressed={ui.inspector}
        title="{t('browser.info')} ({shortcut('Ctrl+I')})"
        aria-label={t('browser.info')}
        onclick={() => (ui.inspector = !ui.inspector)}
      >
        <Icon name="info" size={18} />
      </button>
      <button type="button" class="tb" title={t('browser.more')} aria-label={t('browser.more')} aria-haspopup="menu" onclick={(e) => moreMenu(e.currentTarget)}>
        <Icon name="moreCircle" size={18} />
      </button>

      <div class="search" class:active={archive.query}>
        <Icon name="search" size={14} stroke={1.7} />
        <input
          bind:this={searchInput}
          type="search"
          placeholder={t('browser.searchPlaceholder')}
          aria-label={t('browser.searchPlaceholder')}
          bind:value={archive.query}
          spellcheck="false"
        />
        {#if archive.query}
          <button type="button" class="clear" aria-label={t('common.clear')} onclick={() => (archive.query = '')}>
            <Icon name="xCircle" size={14} />
          </button>
        {/if}
      </div>

      <button type="button" class="btn primary extract" onclick={openExtractSheet}>
        <Icon name="extract" size={15} stroke={1.8} />
        {t('browser.extract')}
      </button>
    </div>
  </TitleBar>

  {#if archive.searching}
    <div class="scopebar" transition:fade={{ duration: 120 }}>
      <span class="caption">{t('browser.searchIn')}</span>
      <Segmented
        label={t('browser.searchIn')}
        size="sm"
        bind:value={archive.scope}
        options={[
          { value: 'folder', label: archive.folder ? `«${title}»` : t('browser.scopeFolder') },
          { value: 'archive', label: t('browser.scopeArchive') },
        ]}
      />
    </div>
  {/if}

  <div class="main">
    <div
      class="browser-pane"
      class:drop={dropActive}
      bind:this={pane}
      tabindex="0"
      role="grid"
      aria-label={title}
      aria-multiselectable="true"
      onpointerdown={(e) => {
        if (e.target === e.currentTarget || (e.target as HTMLElement).classList.contains('body') || (e.target as HTMLElement).classList.contains('cells')) archive.clearSelection();
      }}
      ondragenter={(e) => {
        if (e.dataTransfer?.types.includes('Files')) {
          e.preventDefault();
          dragDepth++;
        }
      }}
      ondragover={(e) => {
        if (e.dataTransfer?.types.includes('Files')) e.preventDefault();
      }}
      ondragleave={() => (dragDepth = Math.max(0, dragDepth - 1))}
      ondrop={() => (dragDepth = 0)}
    >
      {#if archive.loading && !a}
        <div class="loading">
          {#each Array(9) as _, i (i)}
            <div class="sk-row" style:opacity={1 - i * 0.09}>
              <span class="sk ic"></span><span class="sk" style:width="{30 + ((i * 37) % 30)}%"></span><span class="sk sm"></span><span class="sk sm"></span>
            </div>
          {/each}
        </div>
      {:else if archive.items.length === 0}
        <div class="empty">
          {#if archive.searching}
            <Icon name="search" size={34} stroke={1.3} />
            <strong>{t('browser.noResults', { query: archive.query })}</strong>
            <span>{t('browser.noResultsHint')}</span>
          {:else}
            <FileIcon kind="folder" size={56} />
            <strong>{t('browser.emptyFolder')}</strong>
            {#if archive.canEdit}<span>{t('browser.emptyFolderHint')}</span>{/if}
          {/if}
        </div>
      {:else if archive.view === 'list'}
        <ListView onfocusitem={focusPane} />
      {:else}
        <GridView bind:columns={gridCols} />
      {/if}

      {#if dropActive}
        <div class="drop-overlay" class:ro={!archive.canEdit} transition:fade={{ duration: 120 }}>
          <span>
            <Icon name={archive.canEdit ? 'add' : 'lock'} size={18} />
            {archive.canEdit ? t('browser.dropToAdd', { folder: title }) : t('browser.dropReadOnly')}
          </span>
        </div>
      {/if}
    </div>

    {#if ui.inspector}
      <Inspector />
    {/if}
  </div>

  <footer class="footer">
    <nav class="pathbar" aria-label={t('browser.pathBar')}>
      {#each archive.parents as p, i (i)}
        <button type="button" class="crumb" onclick={() => backToParent(i)} title={t('browser.parentArchive', { name: chain[i] })}>
          <FileIcon kind="archive" size={14} ext={extension(chain[i])} />
          <span class="truncate">{chain[i]}</span>
        </button>
        {#each segments(p.childPath).slice(0, -1) as s (s.path)}
          <Icon name="chevronRight" size={10} stroke={2} class="chev" />
          <span class="crumb ghost"><FileIcon kind="folder" size={14} /><span class="truncate">{s.name}</span></span>
        {/each}
        <Icon name="chevronRight" size={10} stroke={2} class="chev" />
      {/each}
      <button type="button" class="crumb" class:current={!archive.folder} onclick={() => archive.navigate('')}>
        <FileIcon kind="archive" size={14} ext={extension(name)} />
        <span class="truncate">{name}</span>
      </button>
      {#each segments(archive.folder) as s (s.path)}
        <Icon name="chevronRight" size={10} stroke={2} class="chev" />
        <button type="button" class="crumb" class:current={s.path === archive.folder} onclick={() => archive.navigate(s.path)}>
          <FileIcon kind="folder" size={14} />
          <span class="truncate">{s.name}</span>
        </button>
      {/each}
    </nav>
    <span class="status truncate" aria-live="polite">{status}</span>
  </footer>
</div>

<style>
  .browser {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    background: var(--bg-content);
  }
  .nav {
    display: flex;
    gap: 0;
  }
  .title {
    flex: 1;
    min-width: 60px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-self: stretch;
    padding: 0 6px;
    line-height: 1.2;
  }
  .title h1 {
    font-size: var(--fs-lg);
    font-weight: 700;
    letter-spacing: -0.015em;
  }
  .sub {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .ro {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 6px;
    padding: 0 6px;
    height: 15px;
    border-radius: 4px;
    background: var(--fill-2);
    color: var(--text-2);
    font-size: var(--fs-xs);
    font-weight: 600;
    vertical-align: 1px;
  }
  .chain {
    display: flex;
    align-items: center;
    gap: 3px;
    min-width: 0;
    margin-top: 1px;
  }
  .chain :global(.chain-sep) {
    color: var(--text-3);
    flex: none;
  }
  .chain-link,
  .chain-cur {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 220px;
    height: 17px;
    padding: 0 6px 0 4px;
    border: 0;
    border-radius: 5px;
    font-size: var(--fs-sm);
  }
  .chain-cur {
    flex: none;
  }
  .chain-link {
    flex: 0 1 auto;
    min-width: 30px;
    background: var(--fill);
    color: var(--text-2);
  }
  .chain-link:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .chain-cur {
    background: var(--accent-tint);
    color: var(--accent-text);
    font-weight: 550;
    border-radius: 5px 0 0 5px;
    padding-right: 4px;
  }
  .chain-close {
    display: grid;
    place-items: center;
    width: 17px;
    height: 17px;
    margin-left: -3px;
    border: 0;
    border-radius: 0 5px 5px 0;
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .chain-close:hover {
    background: var(--accent-tint-2);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }
  .divider {
    width: 1px;
    height: 18px;
    margin: 0 5px;
    background: var(--sep);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 168px;
    height: 28px;
    margin: 0 6px 0 8px;
    padding: 0 6px 0 8px;
    border-radius: 7px;
    background: var(--fill);
    box-shadow: inset 0 0 0 var(--hair) var(--sep);
    color: var(--text-2);
    transition:
      width var(--dur-2) var(--ease),
      box-shadow var(--dur-1);
  }
  .search:focus-within {
    width: 220px;
    box-shadow: 0 0 0 3px var(--focus);
    background: var(--field);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    outline: none;
    font-size: var(--fs);
    color: var(--text);
  }
  .search input::placeholder {
    color: var(--text-3);
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  .clear {
    display: grid;
    place-items: center;
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--text-3);
  }
  .extract {
    height: 28px;
    padding: 0 12px 0 10px;
    border-radius: 7px;
  }

  .scopebar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 16px;
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep);
    background: var(--bg-sunken);
  }

  .main {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .browser-pane:focus-visible {
    box-shadow: none;
  }
  .browser-pane {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    outline: none;
  }
  .drop-overlay {
    position: absolute;
    inset: 6px;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding-bottom: 20px;
    border-radius: 12px;
    border: 2px solid var(--accent);
    background: var(--accent-tint);
    pointer-events: none;
  }
  .drop-overlay span {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 550;
    box-shadow: var(--shadow-pop);
  }
  .drop-overlay.ro {
    border-color: var(--text-3);
    background: var(--fill);
  }
  .drop-overlay.ro span {
    background: var(--material-thick);
    color: var(--text);
  }

  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-3);
    padding-bottom: 40px;
  }
  .empty strong {
    margin-top: 6px;
    color: var(--text);
    font-size: var(--fs-md);
    font-weight: 600;
  }
  .empty span {
    color: var(--text-2);
  }

  .loading {
    padding: 34px 10px;
    display: grid;
    gap: 0;
  }
  .sk-row {
    display: grid;
    grid-template-columns: 18px 1fr 70px 90px;
    gap: 14px;
    align-items: center;
    height: 24px;
    padding: 0 8px;
  }
  .sk {
    height: 9px;
    border-radius: 5px;
    background: var(--fill-2);
    animation: pulse 1.1s ease-in-out infinite alternate;
  }
  .sk.ic {
    height: 16px;
    border-radius: 4px;
  }
  @keyframes pulse {
    to {
      opacity: 0.4;
    }
  }

  .footer {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 28px;
    padding: 0 12px;
    flex: none;
    box-shadow: inset 0 var(--hair) 0 var(--sep-strong);
    background: var(--bg-sunken);
    font-size: var(--fs-sm);
  }
  :global([data-mica='true']) .footer {
    background: transparent;
  }
  .pathbar {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  .pathbar :global(.chev) {
    color: var(--text-3);
    flex: none;
  }
  .crumb {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 200px;
    height: 20px;
    padding: 0 5px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .crumb:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .crumb.ghost {
    pointer-events: none;
  }
  .crumb.current {
    color: var(--text);
    font-weight: 500;
  }
  .status {
    color: var(--text-2);
    flex: 0 1 auto;
  }

  @media (max-width: 980px) {
    .search {
      width: 120px;
    }
    .search:focus-within {
      width: 160px;
    }
  }
</style>
