<script lang="ts">
  import Sheet from './Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { ui, type ScanSheetState } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';
  import { scanCurrent } from '../../stores/actions';

  let { state: st }: { state: ScanSheetState } = $props();
  const r = $derived(st.report);
  const tone = $derived(!r.available ? 'na' : r.clean ? 'ok' : 'bad');

  function split(threat: string) {
    const i = threat.lastIndexOf(': ');
    return i > 0 ? { path: threat.slice(0, i), name: threat.slice(i + 2) } : { path: threat, name: '' };
  }
</script>

<Sheet title={t('scan.title')} subtitle={st.name} width={480} onclose={() => (ui.sheet = null)}>
  {#snippet icon()}
    <div class="sheet-ico"><Icon name="shield" size={22} stroke={1.7} /></div>
  {/snippet}

  <div class="verdict {tone}">
    <span class="big" aria-hidden="true">
      <Icon name={tone === 'ok' ? 'checkCircle' : tone === 'bad' ? 'warning' : 'info'} size={40} stroke={1.5} />
    </span>
    <div>
      {#if tone === 'ok'}
        <h3>{t('scan.clean')}</h3>
        <p>{t('scan.cleanText', { count: r.files })}</p>
      {:else if tone === 'bad'}
        <h3>{t('scan.threats', { count: r.threats.length })}</h3>
        <p>{t('scan.threatsText')}</p>
      {:else}
        <h3>{t('scan.unavailable')}</h3>
        <p>{t('scan.unavailableText')}</p>
      {/if}
    </div>
  </div>

  {#if tone === 'bad'}
    <ul class="threats">
      {#each r.threats as th, i (i)}
        {@const x = split(th)}
        <li>
          <Icon name="xCircle" size={15} />
          <div>
            <strong class="truncate" title={x.path}>{x.path}</strong>
            {#if x.name}<span class="mono">{x.name}</span>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    <span class="sp"></span>
    {#if tone !== 'ok'}
      <button
        type="button"
        class="btn lg"
        onclick={() => {
          ui.sheet = null;
          void scanCurrent();
        }}>{t('scan.again')}</button
      >
    {/if}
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
    background: linear-gradient(180deg, #4cc3ff, #0a84ff);
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.35);
  }
  .verdict {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 18px;
    border-radius: 12px;
  }
  .verdict.ok {
    background: color-mix(in srgb, var(--success) 11%, transparent);
  }
  .verdict.bad {
    background: color-mix(in srgb, var(--danger) 11%, transparent);
  }
  .verdict.na {
    background: var(--fill);
  }
  .big {
    display: grid;
    flex: none;
  }
  .ok .big {
    color: var(--success);
  }
  .bad .big {
    color: var(--danger);
  }
  .na .big {
    color: var(--text-2);
  }
  h3 {
    font-size: var(--fs-lg);
    font-weight: 700;
  }
  .verdict p {
    margin-top: 2px;
    color: var(--text-2);
    line-height: 1.4;
  }
  .threats {
    list-style: none;
    margin: 12px 0 0;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
  }
  .threats li {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 7px 8px;
    color: var(--danger);
  }
  .threats li + li {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .threats div {
    display: grid;
    min-width: 0;
  }
  .threats strong {
    color: var(--text);
    font-weight: 550;
  }
  .threats .mono {
    color: var(--danger);
    font-size: var(--fs-sm);
  }
  .sp {
    flex: 1;
  }
</style>
