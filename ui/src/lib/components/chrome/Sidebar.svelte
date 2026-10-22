<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { t } from '../../i18n/index.svelte';
  import { ui, type ToolId } from '../../stores/ui.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { recents } from '../../stores/recents.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { openArchive, closeArchive } from '../../stores/actions';
  import { extension, hostBasename } from '../../util/tree';
  import type { Node } from '../../util/tree';
  import { FORMAT_LABEL } from '../../util/filetypes';
  import { menu } from '../../stores/menu.svelte';

  const TOOLS: { id: ToolId; icon: GlyphName; key: 'tools.find' | 'tools.repair' | 'tools.convert' | 'tools.test' | 'tools.checksums' | 'tools.splitJoin' | 'tools.benchmark' }[] = [
    { id: 'find', icon: 'findDoc', key: 'tools.find' },
    { id: 'repair', icon: 'wrench', key: 'tools.repair' },
    { id: 'convert', icon: 'convert', key: 'tools.convert' },
    { id: 'test', icon: 'test', key: 'tools.test' },
    { id: 'checksums', icon: 'hash', key: 'tools.checksums' },
    { id: 'split', icon: 'scissors', key: 'tools.splitJoin' },
    { id: 'benchmark', icon: 'gauge', key: 'tools.benchmark' },
  ];

  const expanded = new SvelteSet<string>(['']);
  const mac = $derived(settings.sys.os === 'macos');

  // auto-expand the ancestors of the current folder
  $effect(() => {
    const f = archive.folder;
    if (!f) return;
    const parts = f.split('/');
    for (let i = 1; i < parts.length; i++) expanded.add(parts.slice(0, i).join('/'));
  });

  const inBrowser = $derived(ui.view === 'browser' && !!archive.opened);
  const archiveName = $derived(archive.opened ? hostBasename(archive.opened.info.path) : '');
  const recentList = $derived(
    recents.list.filter((r) => !archive.opened || r.path !== archive.opened.info.path).slice(0, 5),
  );

  function go(path: string) {
    ui.view = 'browser';
    archive.navigate(path);
  }

  function toggle(path: string, e: Event) {
    e.stopPropagation();
    if (expanded.has(path)) expanded.delete(path);
    else expanded.add(path);
  }

  function folderChildren(n: Node) {
    return n.children.filter((c) => c.isDir);
  }

  function archiveMenu(e: MouseEvent) {
    e.preventDefault();
    menu.open({
      x: e.clientX,
      y: e.clientY,
      items: [{ label: t('sidebar.closeArchive'), icon: 'close', action: () => void closeArchive() }],
    });
  }
</script>

{#snippet folderRow(n: Node, depth: number)}
  {@const kids = folderChildren(n)}
  {@const open = expanded.has(n.path)}
  {@const active = inBrowser && archive.folder === n.path}
  <li role="treeitem" aria-expanded={kids.length ? open : undefined} aria-selected={active}>
    <button
      type="button"
      class="item"
      class:active
      style:--depth={depth}
      onclick={() => go(n.path)}
      title={n.name}
    >
      {#if kids.length}
        <span
          class="disclosure"
          class:open
          role="presentation"
          onclick={(e) => toggle(n.path, e)}
        >
          <Icon name="chevronRight" size={10} stroke={2.2} />
        </span>
      {:else}
        <span class="disclosure"></span>
      {/if}
      <span class="ico folder"><Icon name="folder" size={16} /></span>
      <span class="truncate">{n.name}</span>
    </button>
    {#if kids.length && open}
      <ul role="group">
        {#each kids as c (c.path)}
          {@render folderRow(c, depth + 1)}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<nav class="sidebar" aria-label={t('sidebar.label')}>
  <div class="top" data-tauri-drag-region class:mac>
    {#if !mac}
      <div class="brand" data-tauri-drag-region>
        <img src="/icon.svg" alt="" width="20" height="20" />
        <span>Astra Zip</span>
      </div>
    {/if}
  </div>

  <div class="scroll">
    <ul class="list" role="list">
      <li>
        <button type="button" class="item" class:active={ui.view === 'home'} onclick={() => (ui.view = 'home')}>
          <span class="ico"><Icon name="home" size={16} /></span>
          <span class="truncate">{t('sidebar.home')}</span>
        </button>
      </li>
    </ul>

    {#if archive.opened && archive.tree}
      <h2 class="section">{t('sidebar.archive')}</h2>
      <ul class="list tree" role="tree" aria-label={t('sidebar.archive')}>
        <li role="treeitem" aria-expanded={expanded.has('')} aria-selected={inBrowser && archive.folder === ''}>
          <button
            type="button"
            class="item"
            class:active={inBrowser && archive.folder === ''}
            onclick={() => go('')}
            oncontextmenu={archiveMenu}
            title={archive.opened.info.path}
          >
            <span class="disclosure" class:open={expanded.has('')} role="presentation" onclick={(e) => toggle('', e)}>
              <Icon name="chevronRight" size={10} stroke={2.2} />
            </span>
            <span class="ico"><FileIcon kind="archive" size={16} ext={extension(archiveName)} /></span>
            <span class="truncate">{archiveName}</span>
            <span class="badge">{FORMAT_LABEL[archive.opened.info.format]}</span>
          </button>
          {#if expanded.has('')}
            <ul role="group">
              {#each folderChildren(archive.tree.root) as c (c.path)}
                {@render folderRow(c, 1)}
              {/each}
            </ul>
          {/if}
        </li>
      </ul>
    {/if}

    <h2 class="section">{t('sidebar.recents')}</h2>
    <ul class="list" role="list">
      {#each recentList as r (r.path)}
        <li>
          <button type="button" class="item" title={r.path} onclick={() => openArchive(r.path)}>
            <span class="ico"><FileIcon kind="archive" size={16} ext={extension(r.path)} /></span>
            <span class="truncate">{hostBasename(r.path)}</span>
          </button>
        </li>
      {:else}
        <li class="empty">{t('sidebar.noRecents')}</li>
      {/each}
    </ul>

    <h2 class="section">{t('sidebar.tools')}</h2>
    <ul class="list" role="list">
      {#each TOOLS as tool (tool.id)}
        <li>
          <button
            type="button"
            class="item"
            class:active={ui.view === 'tool' && ui.tool === tool.id}
            onclick={() => ui.showTool(tool.id)}
          >
            <span class="ico"><Icon name={tool.icon} size={16} /></span>
            <span class="truncate">{t(tool.key)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </div>

  <div class="bottom">
    <button type="button" class="item" class:active={ui.view === 'settings'} onclick={() => ui.showSettings()}>
      <span class="ico"><Icon name="gear" size={16} /></span>
      <span class="truncate">{t('sidebar.settings')}</span>
    </button>
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    width: var(--sidebar-w);
    height: 100%;
    background: var(--bg-sidebar);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: inset calc(-1 * var(--hair)) 0 0 var(--sep-strong);
    min-width: 0;
  }
  :global([data-wallpaper='true']) .sidebar {
    background: color-mix(in srgb, var(--bg-sidebar) 55%, transparent);
  }
  .top {
    height: var(--toolbar-h);
    flex: none;
    display: flex;
    align-items: center;
    padding: 0 16px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-family: var(--font-display);
    font-weight: 650;
    font-size: var(--fs-md);
    letter-spacing: -0.015em;
    color: var(--text);
  }
  .brand img {
    filter: drop-shadow(0 1px 1.5px rgba(40, 20, 120, 0.3));
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 10px 10px;
  }
  .section {
    margin: 16px 8px 4px;
    font-family: var(--font);
    font-size: var(--fs-sm);
    font-weight: 600;
    letter-spacing: 0;
    color: var(--text-3);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .list li {
    min-width: 0;
  }
  .list ul {
    list-style: none;
    margin: 1px 0 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .item {
    --depth: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 28px;
    padding: 0 8px 0 calc(8px + var(--depth) * 14px);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
    text-align: left;
    min-width: 0;
  }
  .tree .item {
    padding-left: calc(2px + var(--depth) * 14px);
  }
  .item:hover {
    background: var(--fill);
  }
  .item.active {
    background: var(--fill-3);
  }
  .item:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus);
  }
  .ico {
    display: grid;
    place-items: center;
    width: 18px;
    color: var(--accent);
    flex: none;
  }
  .ico.folder {
    color: color-mix(in srgb, var(--accent) 80%, #4aa3f5);
  }
  .disclosure {
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    flex: none;
    color: var(--text-3);
    border-radius: 3px;
    transition: transform var(--dur-2) var(--ease);
  }
  .disclosure.open {
    transform: rotate(90deg);
  }
  .disclosure:hover {
    color: var(--text);
  }
  .badge {
    margin-left: auto;
    padding: 0 5px;
    height: 15px;
    line-height: 15px;
    border-radius: 4px;
    background: var(--fill-2);
    color: var(--text-2);
    font-size: 9.5px;
    font-weight: 650;
    letter-spacing: 0.02em;
    flex: none;
  }
  .empty {
    padding: 4px 10px;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .bottom {
    padding: 8px 10px 10px;
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
</style>
