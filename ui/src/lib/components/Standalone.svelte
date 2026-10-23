<script lang="ts">
  // Tiny window used when Explorer launches the app just to run one job.
  import ProgressHud from './ProgressHud.svelte';
  import WindowControls from './chrome/WindowControls.svelte';
  import { jobs } from '../stores/jobs.svelte';
  import { settings } from '../stores/settings.svelte';
  import { t } from '../i18n/index.svelte';
  import { ui } from '../stores/ui.svelte';
  import { api } from '../api';

  // A question (file already exists, password) needs more room than the
  // progress bar: grow while it is open, then shrink back.
  const asking = $derived(!!jobs.pendingConflict || !!ui.passwordDialog || !!ui.confirmDialog);
  $effect(() => {
    void api.window.fitStandalone(asking);
  });
</script>

<div class="standalone" data-tauri-drag-region>
  <header data-tauri-drag-region>
    <img src="/icon.svg" alt="" width="18" height="18" />
    <span data-tauri-drag-region>Astra Zip</span>
    <span class="sp" data-tauri-drag-region></span>
    {#if settings.sys.os !== 'macos'}<WindowControls />{/if}
  </header>
  <div class="body">
    {#if jobs.visible.length}
      <ProgressHud standalone />
    {:else}
      <p class="done">{t('startup.done')}</p>
    {/if}
  </div>
</div>

<style>
  .standalone {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--material-thick);
  }
  :global([data-mica='true']) .standalone {
    background: transparent;
  }
  /* browser mock: show it as the small window the shell would open */
  :global([data-wallpaper='true']) .standalone {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 440px;
    height: 210px;
    transform: translate(-50%, -50%);
    border-radius: 12px;
    overflow: hidden;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 10px 0 14px;
    font-weight: 600;
  }
  .sp {
    flex: 1;
    align-self: stretch;
  }
  .body {
    flex: 1;
    display: flex;
    align-items: center;
    padding: 0 8px 12px;
  }
  .done {
    width: 100%;
    text-align: center;
    color: var(--text-2);
  }
</style>
