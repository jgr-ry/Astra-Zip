<script lang="ts">
  import { i18n } from '../../i18n/index.svelte';

  /** fraction = packed / size (lower is better) */
  let { fraction }: { fraction: number | null } = $props();
  const pct = $derived(fraction === null ? null : Math.max(0, Math.min(1, fraction)));
</script>

{#if pct === null}
  <span class="none">—</span>
{:else}
  <span class="ratio" title={i18n.percent(pct)}>
    <span class="bar"><span class="fill" style:width="{Math.max(3, pct * 100)}%"></span></span>
    <span class="num tnum">{i18n.percent(pct)}</span>
  </span>
{/if}

<style>
  .ratio {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .bar {
    flex: 1;
    max-width: 34px;
    min-width: 16px;
    height: 4px;
    border-radius: 2px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 75%, var(--text-3));
  }
  :global(.browser-pane:focus-within .selected) .bar {
    background: rgba(255, 255, 255, 0.3);
  }
  :global(.browser-pane:focus-within .selected) .fill {
    background: #fff;
  }
  :global(.browser-pane:focus-within .selected) .num {
    color: rgba(255, 255, 255, 0.9);
  }
  .num {
    font-size: var(--fs-sm);
    color: var(--text-2);
    min-width: 30px;
    text-align: right;
  }
  .none {
    color: var(--text-3);
  }
</style>
