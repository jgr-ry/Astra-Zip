<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../api';
  import { t } from '../../i18n/index.svelte';

  let maximized = $state(false);

  onMount(() => {
    let off: (() => void) | undefined;
    void api.window.isMaximized().then((m) => (maximized = m));
    void api.window
      .onResized(async () => {
        maximized = await api.window.isMaximized();
      })
      .then((u) => (off = u));
    return () => off?.();
  });
</script>

<div class="wc" role="group" aria-label="Ventana">
  <button type="button" class="min" title={t('window.minimize')} aria-label={t('window.minimize')} onclick={() => api.window.minimize()}>
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 5.5h8" /></svg>
  </button>
  <button
    type="button"
    class="max"
    title={maximized ? t('window.restore') : t('window.maximize')}
    aria-label={maximized ? t('window.restore') : t('window.maximize')}
    onclick={() => api.window.toggleMaximize()}
  >
    {#if maximized}
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="1" y="3" width="6" height="6" rx="1.4" /><path d="M3 3V2.4C3 1.6 3.6 1 4.4 1h3.2C8.4 1 9 1.6 9 2.4v3.2C9 6.4 8.4 7 7.6 7H7" /></svg>
    {:else}
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="1" y="1" width="8" height="8" rx="1.8" /></svg>
    {/if}
  </button>
  <button type="button" class="close" title={t('window.close')} aria-label={t('window.close')} onclick={() => api.window.close()}>
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" /></svg>
  </button>
</div>

<style>
  .wc {
    display: flex;
    align-self: stretch;
    align-items: stretch;
    margin-left: 6px;
    margin-right: -10px;
  }
  button {
    display: grid;
    place-items: center;
    width: 44px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    transition:
      background var(--dur-1),
      color var(--dur-1);
  }
  button:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  button:active {
    background: var(--fill-3);
  }
  .close:hover {
    background: #e81123;
    color: #fff;
  }
  .close:active {
    background: #c50f1f;
    color: #fff;
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.1;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
