<script lang="ts">
  import FileIcon from '../../icons/FileIcon.svelte';
  import RenameField from './RenameField.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { kindOfName } from '../../util/filetypes';
  import { extension, type Node } from '../../util/tree';
  import { activate, armDragOut, contextMenuFor } from './browserActions';

  let { columns = $bindable(1) }: { columns?: number } = $props();

  const CELL = 112;
  let width = $state(600);
  let scroller: HTMLDivElement;

  $effect(() => {
    columns = Math.max(1, Math.floor((width - 24) / CELL));
  });

  $effect(() => {
    const f = archive.focusPath;
    if (!f || !scroller) return;
    const el = scroller.querySelector(`[data-path="${CSS.escape(f)}"]`) as HTMLElement | null;
    el?.scrollIntoView({ block: 'nearest' });
  });

  function click(e: MouseEvent, n: Node) {
    archive.select(n.path, e.shiftKey ? 'range' : e.ctrlKey || e.metaKey ? 'toggle' : 'single');
  }

  function ctx(e: MouseEvent, n: Node | null) {
    e.preventDefault();
    e.stopPropagation();
    if (n && !archive.selection.has(n.path)) archive.select(n.path, 'single');
    if (!n) archive.clearSelection();
    contextMenuFor(n ? archive.selectedNodes : [], e.clientX, e.clientY);
  }
</script>

<div
  class="grid"
  bind:this={scroller}
  bind:clientWidth={width}
  oncontextmenu={(e) => ctx(e, null)}
  role="presentation"
>
  <div class="cells" role="listbox" aria-multiselectable="true" aria-label={t('browser.viewGrid')} style:grid-template-columns="repeat({columns}, 1fr)">
    {#each archive.items as n (n.path)}
      {@const sel = archive.selection.has(n.path)}
      <div
        class="cell"
        class:selected={sel}
        role="option"
        aria-selected={sel}
        tabindex="-1"
        data-path={n.path}
        onclick={(e) => click(e, n)}
        onpointerdown={(e) => armDragOut(e, n)}
        ondragstart={(e) => e.preventDefault()}
        ondblclick={() => activate(n)}
        oncontextmenu={(e) => ctx(e, n)}
        onkeydown={() => {}}
        title={n.name}
      >
        <span class="icon">
          <FileIcon kind={kindOfName(n.name, n.isDir)} size={60} ext={extension(n.name)} locked={n.encrypted && !n.isDir} />
        </span>
        {#if archive.renaming === n.path}
          <RenameField node={n} center />
        {:else}
          <span class="name">{n.name}</span>
        {/if}
        <span class="meta tnum">{n.isDir ? t('common.items', { count: n.children.length }) : i18n.size(n.size)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .grid {
    flex: 1;
    overflow: auto;
    min-height: 0;
    padding: 14px 12px 20px;
  }
  .cells {
    display: grid;
    gap: 6px 0;
    justify-items: center;
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 104px;
    padding: 4px 4px 6px;
    border-radius: 8px;
    outline: none;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 76px;
    height: 70px;
    border-radius: 8px;
    transition: background var(--dur-1);
  }
  .selected .icon {
    background: var(--fill-2);
  }
  .name {
    max-width: 100%;
    padding: 1px 5px;
    border-radius: 4px;
    font-size: var(--fs-sm);
    line-height: 1.3;
    text-align: center;
    word-break: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .selected .name {
    background: var(--sel-inactive);
  }
  :global(.browser-pane:focus-within) .selected .name {
    background: var(--accent-sel);
    color: #fff;
  }
  .meta {
    font-size: var(--fs-xs);
    color: var(--text-3);
  }
</style>
