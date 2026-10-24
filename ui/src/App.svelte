<script lang="ts">
  import { onMount } from 'svelte';
  import { fade } from 'svelte/transition';
  import { api } from './lib/api';
  import Sidebar from './lib/components/chrome/Sidebar.svelte';
  import Home from './lib/components/home/Home.svelte';
  import Browser from './lib/components/browser/Browser.svelte';
  import Tools from './lib/components/tools/Tools.svelte';
  import Settings from './lib/components/settings/Settings.svelte';
  import ExtractSheet from './lib/components/sheets/ExtractSheet.svelte';
  import CompressSheet from './lib/components/sheets/CompressSheet.svelte';
  import ConfirmDialog from './lib/components/dialogs/ConfirmDialog.svelte';
  import PasswordDialog from './lib/components/dialogs/PasswordDialog.svelte';
  import ConflictDialog from './lib/components/dialogs/ConflictDialog.svelte';
  import ProgressHud from './lib/components/ProgressHud.svelte';
  import Toasts from './lib/components/Toasts.svelte';
  import QuickLook from './lib/components/QuickLook.svelte';
  import Menu from './lib/components/controls/Menu.svelte';
  import Standalone from './lib/components/Standalone.svelte';
  import { ui } from './lib/stores/ui.svelte';
  import { archive } from './lib/stores/archive.svelte';
  import { jobs } from './lib/stores/jobs.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import { recents } from './lib/stores/recents.svelte';
  import { passwords } from './lib/stores/passwords.svelte';
  import { updates } from './lib/stores/updates.svelte';
  import { pending } from './lib/stores/pending.svelte';
  import Setup from './lib/components/setup/Setup.svelte';
  import WhatsNewSheet from './lib/components/sheets/WhatsNewSheet.svelte';
  import ScanSheet from './lib/components/sheets/ScanSheet.svelte';
  import BatchSheet from './lib/components/sheets/BatchSheet.svelte';
  import BatchResultSheet from './lib/components/sheets/BatchResultSheet.svelte';
  import { closeArchive, handleDrop, handleStartup, pickAndOpen, pickSourcesAndCompress } from './lib/stores/actions';
  import { runDemo } from './lib/demo';

  let ready = $state(false);
  // A small window opened for one Explorer job: only its progress, nothing else.
  const mini = api.windowLabel.startsWith('mini-');
  if (mini) ui.view = 'standalone';

  onMount(() => {
    const offs: (() => void)[] = [];
    (async () => {
      await settings.load();
      await jobs.start();
      offs.push(await api.listen('app://open', (req) => void handleStartup(req)));
      offs.push(await api.listen('app://drop', ({ paths }) => {
        ui.dragging = false;
        void handleDrop(paths);
      }));
      offs.push(await api.listen('app://drag-enter', () => (ui.dragging = true)));
      offs.push(await api.listen('app://drag-leave', () => (ui.dragging = false)));
      if (!mini) {
        void recents.refresh();
        void pending.refresh();
        void passwords.load();
        await updates.start();
      }
      ready = true;
      const req = await api.startupRequest().catch(() => null);
      const standalone = mini || !!req?.standalone;
      if (!standalone && !settings.value.setupDone) ui.setup = true;
      else if (!standalone) {
        const wn = await api.whatsNew().catch(() => null);
        if (wn && wn.items.length) ui.whatsNew = wn;
      }
      if (req) await handleStartup(req);
      if (api.isMock) {
        document.documentElement.dataset.wallpaper = 'true';
        await runDemo(location.hash);
        window.addEventListener('hashchange', () => location.reload());
      }
    })();
    return () => offs.forEach((f) => f());
  });

  // global shortcuts
  function onkeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod || ui.modal || ui.view === 'standalone') return;
    const k = e.key.toLowerCase();
    if (k === 'o') {
      e.preventDefault();
      void pickAndOpen();
    } else if (k === 'n') {
      e.preventDefault();
      void pickSourcesAndCompress();
    } else if (k === ',') {
      e.preventDefault();
      ui.showSettings();
    } else if (k === 'w' && archive.opened && ui.view === 'browser') {
      e.preventDefault();
      void closeArchive();
    }
  }

  // HTML5 file drag & drop — only used in the browser mock (Tauri sends app://drag-* and app://drop).
  let depth = 0;
  function isFileDrag(e: DragEvent) {
    return !!e.dataTransfer?.types.includes('Files');
  }
  function ondragenter(e: DragEvent) {
    if (!api.isMock || !isFileDrag(e)) return;
    e.preventDefault();
    depth++;
    ui.dragging = true;
  }
  function ondragleave() {
    if (!api.isMock) return;
    depth = Math.max(0, depth - 1);
    if (!depth) ui.dragging = false;
  }
  function ondragover(e: DragEvent) {
    if (isFileDrag(e)) e.preventDefault();
  }
  function ondrop(e: DragEvent) {
    if (!isFileDrag(e)) return;
    e.preventDefault();
    depth = 0;
    ui.dragging = false;
    if (!api.isMock) return;
    const names = [...(e.dataTransfer?.files ?? [])].map((f) => `C:\\Users\\JoseGR\\Desktop\\${f.name}`);
    void handleDrop(names);
  }

  const conflictJob = $derived(jobs.pendingConflict);
  const showSidebar = $derived(ui.sidebar && ui.view !== 'settings' && ui.view !== 'standalone');
</script>

<svelte:window {onkeydown} {ondragenter} {ondragleave} {ondragover} {ondrop} />
<svelte:document oncontextmenu={(e) => {
  const el = e.target as HTMLElement;
  if (!el.closest('input, textarea')) e.preventDefault();
}} />

{#if ui.view === 'standalone'}
  <Standalone />
{:else}
  <div class="window" class:ready>
    {#if showSidebar}
      <Sidebar />
    {/if}
    <main class="main">
      {#if ui.view === 'home'}
        <Home />
      {:else if ui.view === 'browser'}
        {#if archive.opened || archive.loading}
          <Browser />
        {:else}
          <Home />
        {/if}
      {:else if ui.view === 'tool'}
        <Tools />
      {:else if ui.view === 'settings'}
        <Settings />
      {/if}
    </main>
  </div>

  {#if ui.sheet?.type === 'extract' && archive.opened}
    <ExtractSheet state={ui.sheet} />
  {:else if ui.sheet?.type === 'compress'}
    <CompressSheet state={ui.sheet} />
  {:else if ui.sheet?.type === 'scan'}
    <ScanSheet state={ui.sheet} />
  {:else if ui.sheet?.type === 'batch'}
    <BatchSheet state={ui.sheet} />
  {:else if ui.sheet?.type === 'batchResult'}
    <BatchResultSheet state={ui.sheet} />
  {/if}

  {#if ui.quickLook && archive.opened}
    <QuickLook />
  {/if}

  <ProgressHud />
  <Toasts />
{/if}

{#if conflictJob}
  {#key conflictJob.id}
    <ConflictDialog job={conflictJob} />
  {/key}
{/if}
{#if ui.setup && ui.view !== 'standalone'}
  <Setup />
{/if}
{#if ui.whatsNew && !ui.setup}
  <WhatsNewSheet />
{/if}
{#if ui.passwordDialog}
  <PasswordDialog />
{/if}
{#if ui.confirmDialog}
  <ConfirmDialog />
{/if}
<Menu />

{#if !ready}
  <div class="boot" out:fade={{ duration: 200 }}></div>
{/if}

<style>
  .window {
    display: flex;
    height: 100%;
    overflow: hidden;
  }
  :global([data-wallpaper='true']) .window {
    /* browser mock: the window floats over a wallpaper like a real macOS/Win11 window */
    position: absolute;
    inset: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    height: 100%;
    position: relative;
  }
  .boot {
    position: fixed;
    inset: 0;
    z-index: 2000;
    background: var(--bg-window);
  }
</style>
