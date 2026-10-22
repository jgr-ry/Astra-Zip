<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../icons/Icon.svelte';
  import FileIcon from '../icons/FileIcon.svelte';
  import { ui } from '../stores/ui.svelte';
  import { archive } from '../stores/archive.svelte';
  import { api, toAzError, type AzError, type Preview } from '../api';
  import { i18n, t } from '../i18n/index.svelte';
  import { isCodeName, kindOfName } from '../util/filetypes';
  import { extension } from '../util/tree';
  import { extractToPicked, openEntry, unlockForPreview } from '../stores/actions';

  const list = $derived(archive.quickLookList);
  const idx = $derived(list.findIndex((n) => n.path === ui.quickLook));
  const node = $derived(idx >= 0 ? list[idx] : archive.tree?.byPath.get(ui.quickLook ?? '') ?? null);

  let preview = $state<Preview | null>(null);
  let error = $state<AzError | null>(null);
  let loading = $state(false);
  let panel: HTMLDivElement;

  $effect(() => {
    const n = node;
    const a = archive.opened;
    preview = null;
    error = null;
    if (!n?.entry || !a) return;
    loading = true;
    let cancelled = false;
    api
      .previewEntry(a.id, n.entry.index)
      .then((p) => {
        if (!cancelled) preview = p;
      })
      .catch((e) => {
        if (!cancelled) error = toAzError(e);
      })
      .finally(() => {
        if (!cancelled) loading = false;
      });
    return () => (cancelled = true);
  });

  $effect(() => {
    queueMicrotask(() => panel?.focus());
  });

  function move(d: number) {
    if (!list.length) return;
    const next = list[(Math.max(0, idx) + d + list.length) % list.length];
    ui.quickLook = next.path;
    archive.select(next.path, 'single');
  }

  function close() {
    ui.quickLook = null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' || e.key === ' ') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
      e.preventDefault();
      move(1);
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
      e.preventDefault();
      move(-1);
    } else if (e.key === 'Enter') {
      if (node?.entry) void openEntry(node.entry.index);
    }
  }

  const lines = $derived(preview?.kind === 'text' && preview.text ? preview.text.replace(/\n$/, '').split('\n') : []);
  const code = $derived(!!node && isCodeName(node.name));
</script>

<div class="scrim" transition:fade={{ duration: 180 }} onpointerdown={close} role="presentation"></div>
<div class="wrap">
  <div
    class="ql"
    role="dialog"
    aria-modal="true"
    aria-label="{t('quicklook.label')}: {node?.name ?? ''}"
    tabindex="-1"
    bind:this={panel}
    {onkeydown}
    transition:scale={{ start: 0.92, duration: 260, easing: cubicOut, opacity: 0 }}
  >
    {#if node}
      <header>
        <button type="button" class="tb" aria-label={t('common.close')} title={t('common.close')} onclick={close}>
          <Icon name="close" size={15} />
        </button>
        <div class="nav">
          <button type="button" class="tb" disabled={list.length < 2} aria-label={t('quicklook.prev')} title={t('quicklook.prev')} onclick={() => move(-1)}>
            <Icon name="back" size={16} stroke={1.8} />
          </button>
          <button type="button" class="tb" disabled={list.length < 2} aria-label={t('quicklook.next')} title={t('quicklook.next')} onclick={() => move(1)}>
            <Icon name="forward" size={16} stroke={1.8} />
          </button>
        </div>
        <div class="title">
          <strong class="truncate">{node.name}</strong>
          <span class="tnum">
            {i18n.size(node.size)}{#if idx >= 0 && list.length > 1}{' · '}{t('quicklook.position', { index: idx + 1, total: list.length })}{/if}
          </span>
        </div>
        <button type="button" class="btn" onclick={() => node?.entry && openEntry(node.entry.index)}>
          <Icon name="open" size={14} />{t('quicklook.open')}
        </button>
        <button type="button" class="btn" onclick={() => node && extractToPicked([node.path])}>
          <Icon name="extract" size={14} />{t('quicklook.extract')}
        </button>
      </header>

      <div class="content" class:dark-bg={preview?.kind === 'binary'}>
        {#if loading && !preview}
          <div class="center muted">{t('quicklook.loading')}</div>
        {:else if error}
          <div class="center">
            <FileIcon kind={kindOfName(node.name)} size={96} ext={extension(node.name)} locked={node.encrypted} />
            {#if error.kind === 'passwordRequired' || error.kind === 'wrongPassword'}
              <strong>{t('quicklook.encrypted')}</strong>
              <button
                type="button"
                class="btn"
                onclick={async () => {
                  if (await unlockForPreview()) {
                    const p = ui.quickLook;
                    ui.quickLook = null;
                    queueMicrotask(() => (ui.quickLook = p));
                  }
                }}>{t('quicklook.enterPassword')}</button
              >
            {:else}
              <strong>{t('quicklook.noPreview')}</strong>
              <span class="muted">{error.message}</span>
            {/if}
          </div>
        {:else if preview?.kind === 'image' && preview.dataUrl}
          <div class="image checker">
            <img src={preview.dataUrl} alt={node.name} />
          </div>
        {:else if preview?.kind === 'text'}
          <div class="text" class:code>
            {#if code}
              <pre><code>{#each lines as line, i (i)}<span class="ln">{i + 1}</span>{line}{'\n'}{/each}</code></pre>
            {:else}
              <pre class="prose">{preview.text}</pre>
            {/if}
          </div>
        {:else if preview?.kind === 'binary' && preview.hex}
          <div class="text hex">
            <pre>{preview.hex}</pre>
          </div>
        {:else}
          <div class="center">
            <FileIcon kind={kindOfName(node.name)} size={96} ext={extension(node.name)} />
            <strong>{t('quicklook.noPreview')}</strong>
          </div>
        {/if}
        {#if preview?.truncated}
          <div class="trunc">{t('quicklook.truncated')}</div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 400;
    background: rgba(0, 0, 0, 0.28);
  }
  .wrap {
    position: fixed;
    inset: 0;
    z-index: 401;
    display: grid;
    place-items: center;
    padding: 40px;
    pointer-events: none;
  }
  .ql {
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    width: min(860px, 100%);
    height: min(640px, 100%);
    border-radius: 14px;
    overflow: hidden;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 10px;
    flex: none;
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep-strong);
  }
  .nav {
    display: flex;
  }
  .title {
    flex: 1;
    min-width: 0;
    display: grid;
    text-align: center;
    line-height: 1.25;
  }
  .title strong {
    font-weight: 650;
  }
  .title span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .content {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-content);
  }
  .center {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
  }
  .center strong {
    font-size: var(--fs-md);
  }
  .muted {
    color: var(--text-2);
  }
  .image {
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    padding: 16px;
  }
  .image {
    position: relative;
  }
  .image img {
    position: absolute;
    inset: 20px;
    width: calc(100% - 40px);
    height: calc(100% - 40px);
    object-fit: contain;
    border-radius: 4px;
    box-shadow: 0 2px 12px rgba(0, 0, 0, 0.15);
  }
  .checker {
    background-color: #fff;
    background-image:
      linear-gradient(45deg, #e9e9ee 25%, transparent 25%),
      linear-gradient(-45deg, #e9e9ee 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #e9e9ee 75%),
      linear-gradient(-45deg, transparent 75%, #e9e9ee 75%);
    background-size: 16px 16px;
    background-position:
      0 0,
      0 8px,
      8px -8px,
      -8px 0;
  }
  :global([data-theme='dark']) .checker {
    background-color: #2a2a2d;
    background-image:
      linear-gradient(45deg, #333337 25%, transparent 25%),
      linear-gradient(-45deg, #333337 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #333337 75%),
      linear-gradient(-45deg, transparent 75%, #333337 75%);
  }
  .text {
    flex: 1;
    overflow: auto;
    user-select: text;
  }
  pre {
    margin: 0;
    padding: 16px 20px;
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.6;
    tab-size: 4;
    white-space: pre;
    color: var(--text);
  }
  pre.prose {
    font-family: var(--mono);
    white-space: pre-wrap;
    max-width: 80ch;
  }
  .code pre {
    padding-left: 0;
  }
  .ln {
    display: inline-block;
    width: 44px;
    padding-right: 14px;
    margin-right: 12px;
    text-align: right;
    color: var(--text-3);
    user-select: none;
    box-shadow: inset -1px 0 0 var(--sep);
  }
  .hex pre {
    color: var(--text-2);
    font-size: 11.5px;
  }
  .trunc {
    padding: 6px 12px;
    font-size: var(--fs-sm);
    color: var(--text-2);
    text-align: center;
    box-shadow: inset 0 var(--hair) 0 var(--sep);
    background: var(--bg-sunken);
  }
</style>
