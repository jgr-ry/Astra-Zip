<script lang="ts">
  import type { Snippet } from 'svelte';
  import WindowControls from './WindowControls.svelte';
  import { settings } from '../../stores/settings.svelte';

  let {
    children,
    leading = false,
    controls = true,
    bordered = true,
  }: {
    children?: Snippet;
    /** this bar starts at the window's left edge (no sidebar): leave room for macOS traffic lights */
    leading?: boolean;
    controls?: boolean;
    bordered?: boolean;
  } = $props();

  const mac = $derived(settings.sys.os === 'macos');
</script>

<header class="titlebar" class:bordered class:leading={leading && mac} data-tauri-drag-region>
  {@render children?.()}
  {#if controls && !mac}
    <WindowControls />
  {/if}
</header>

<style>
  .titlebar {
    position: relative;
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--toolbar-h);
    padding: 0 10px 0 12px;
    flex: none;
    min-width: 0;
  }
  .titlebar.leading {
    padding-left: 84px;
  }
  .titlebar.bordered {
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep-strong);
  }
</style>
