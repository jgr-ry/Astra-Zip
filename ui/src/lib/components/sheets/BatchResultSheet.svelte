<script lang="ts">
  import Sheet from './Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import { ui, type BatchResultSheetState } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';
  import { api } from '../../api';
  import { extension, hostBasename } from '../../util/tree';

  let { state: st }: { state: BatchResultSheetState } = $props();
  const ok = $derived(st.items.filter((i) => !i.error).length);
  const failed = $derived(st.items.length - ok);
  const damaged = $derived(st.items.some((i) => !!i.warnings?.length));
  import { errorMessage, extractBatch } from '../../stores/actions';
  import type { BatchItem } from '../../api';

  let busy = $state<string | null>(null);
  /** Runs one archive again, using it up as it is extracted (no room was left for both). */
  async function saveSpace(it: BatchItem) {
    if (!st.retry || busy) return;
    busy = it.archive;
    const r = st.retry;
    const again = await extractBatch([it.archive], r.dest, r.smart, { silent: true, folder: r.folder, saveSpace: true });
    busy = null;
    if (again?.[0]) st.items = st.items.map((x) => (x.archive === it.archive ? again[0] : x));
  }
</script>

<Sheet
  title={t('batch.resultTitle')}
  subtitle={failed ? `${t('batch.resultOk', { count: ok })} · ${t('batch.resultFailed', { count: failed })}` : t('batch.resultOk', { count: ok })}
  width={600}
  onclose={() => (ui.sheet = null)}
>
  {#snippet icon()}
    <div class="sheet-ico" class:warn={failed > 0 || damaged}><Icon name={failed || damaged ? 'warning' : 'checkCircle'} size={22} stroke={1.7} /></div>
  {/snippet}

  <ul class="list">
    {#each st.items as it (it.archive)}
      <li class:err={!!it.error}>
        <FileIcon kind="archive" size={22} ext={extension(it.archive)} />
        <div class="names">
          <strong class="truncate" title={it.archive}>{hostBasename(it.archive)}</strong>
          {#if it.error}
            <span class="e truncate" title={it.error.message}><Icon name="xCircle" size={12} />{errorMessage(it.error)}</span>
          {:else if it.warnings?.length}
            <span class="e truncate" title={it.warnings.join('\n')}><Icon name="warning" size={12} />{t('pending.warnings', { count: it.warnings.length })}</span>
          {:else}
            <span class="d truncate" title={it.dest ?? ''}><Icon name="chevronRight" size={10} stroke={2} />{it.dest}</span>
          {/if}
        </div>
        {#if it.error?.kind === 'noSpace' && st.retry}
          <button type="button" class="btn sm" disabled={!!busy} onclick={() => saveSpace(it)}>{t('extract.saveSpace')}</button>
        {/if}
        {#if !it.error}
          <span class="n tnum">{t('batch.files', { count: it.files })}</span>
          {#if it.dest}
            <button type="button" class="btn sm" onclick={() => it.dest && api.revealPath(it.dest)}>{t('batch.show')}</button>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>

  {#snippet footer()}
    <span class="sp"></span>
    <button type="button" class="btn lg primary" data-autofocus onclick={() => (ui.sheet = null)}>{t('common.done')}</button>
  {/snippet}
</Sheet>

<style>
  .sheet-ico {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 11px;
    color: #fff;
    background: linear-gradient(180deg, #4cd964, #1f9d3f);
  }
  .sheet-ico.warn {
    background: linear-gradient(180deg, #ffb340, #f08a00);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 46px;
    padding: 6px 8px;
  }
  .list li + li {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .names {
    flex: 1;
    display: grid;
    min-width: 0;
  }
  .names strong {
    font-weight: 550;
  }
  .d,
  .e {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-sm);
  }
  .d {
    color: var(--text-2);
  }
  .e {
    color: var(--danger);
  }
  .n {
    color: var(--text-2);
    font-size: var(--fs-sm);
    flex: none;
  }
  .sp {
    flex: 1;
  }
</style>
