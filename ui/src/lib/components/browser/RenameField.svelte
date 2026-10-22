<script lang="ts">
  import { onMount } from 'svelte';
  import { archive } from '../../stores/archive.svelte';
  import { renamePath } from '../../stores/actions';
  import { isValidName, type Node } from '../../util/tree';
  import { t } from '../../i18n/index.svelte';

  let { node, center = false }: { node: Node; center?: boolean } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(node.name);
  let input: HTMLInputElement;
  let done = false;

  const siblings = $derived(new Set((node.parent?.children ?? []).filter((c) => c !== node).map((c) => c.name.toLowerCase())));
  const error = $derived(
    !isValidName(value) ? t('browser.renameInvalid') : siblings.has(value.trim().toLowerCase()) ? t('browser.renameExists') : null,
  );

  onMount(() => {
    input.focus();
    const dot = node.isDir ? -1 : node.name.lastIndexOf('.');
    input.setSelectionRange(0, dot > 0 ? dot : node.name.length);
  });

  function finish(commit: boolean) {
    if (done) return;
    done = true;
    archive.renaming = null;
    if (commit && !error && value.trim() !== node.name) void renamePath(node.path, value);
  }
</script>

<span class="rename" class:center>
  <input
    bind:this={input}
    bind:value
    class:invalid={!!error}
    aria-label={t('menu.rename')}
    aria-invalid={!!error}
    spellcheck="false"
    onkeydown={(e) => {
      e.stopPropagation();
      if (e.key === 'Enter') finish(true);
      else if (e.key === 'Escape') finish(false);
    }}
    onblur={() => finish(true)}
    onclick={(e) => e.stopPropagation()}
    ondblclick={(e) => e.stopPropagation()}
  />
  {#if error}<span class="err" role="alert">{error}</span>{/if}
</span>

<style>
  .rename {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  input {
    width: 100%;
    height: 20px;
    padding: 0 4px;
    margin-left: -4px;
    border: 0;
    border-radius: 4px;
    background: var(--bg-content);
    color: var(--text);
    box-shadow: 0 0 0 2px var(--accent);
    font-size: var(--fs);
    outline: none;
  }
  .center input {
    text-align: center;
    margin-left: 0;
  }
  input.invalid {
    box-shadow: 0 0 0 2px var(--danger);
  }
  .err {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 5;
    padding: 4px 8px;
    border-radius: 6px;
    background: var(--danger);
    color: #fff;
    font-size: var(--fs-sm);
    white-space: nowrap;
    box-shadow: var(--shadow-pop);
  }
</style>
