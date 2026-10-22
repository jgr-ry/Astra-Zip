<script lang="ts">
  import Dialog from './Dialog.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { kindOfName } from '../../util/filetypes';

  const c = $derived(ui.confirmDialog!);
</script>

<Dialog label={c.title} width={c.items?.length ? 420 : 340} onclose={() => c.resolve(false)}>
  <div class="body">
    <img class="appicon" src="/icon.svg" alt="" width="52" height="52" />
    <h2>{c.title}</h2>
    {#if c.text}<p>{c.text}</p>{/if}
    {#if c.items?.length}
      <ul class="items">
        {#each c.items.slice(0, 6) as it (it.path)}
          <li>
            <FileIcon kind={kindOfName(it.name, it.isDir)} size={16} />
            <span class="truncate">{it.name}</span>
            <span class="sz tnum">{i18n.size(it.size)}</span>
          </li>
        {/each}
        {#if c.items.length > 6}<li class="more">+{c.items.length - 6}</li>{/if}
      </ul>
    {/if}
  </div>
  <div class="buttons">
    <button type="button" class="btn lg" onclick={() => c.resolve(false)}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" class:danger={c.danger} onclick={() => c.resolve(true)} data-autofocus>{c.confirmLabel}</button>
  </div>
</Dialog>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
  }
  .appicon {
    margin-bottom: 6px;
    filter: drop-shadow(0 2px 4px rgba(40, 20, 120, 0.25));
  }
  h2 {
    font-size: var(--fs-md);
    font-weight: 700;
    line-height: 1.3;
  }
  p {
    color: var(--text-2);
    font-size: var(--fs-sm);
    line-height: 1.4;
  }
  .items {
    list-style: none;
    width: 100%;
    margin: 8px 0 0;
    padding: 4px;
    border-radius: 8px;
    background: var(--fill);
    text-align: left;
  }
  .items li {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    padding: 0 6px;
  }
  .items .truncate {
    flex: 1;
  }
  .sz,
  .more {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-top: 18px;
  }
</style>
