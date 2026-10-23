<script lang="ts">
  import { onMount } from 'svelte';
  import ToolPage from './ToolPage.svelte';
  import FilePick from './FilePick.svelte';
  import Icon from '../../icons/Icon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { api, type RepairReport } from '../../api';
  import { jobs } from '../../stores/jobs.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';
  import { openArchive, reportError } from '../../stores/actions';
  import { hostBasename, hostDirname, hostJoin, stripArchiveExt } from '../../util/tree';

  let path = $state<string | null>(null);
  let keepDamaged = $state(true);
  let output = $state('');
  let busy = $state(false);
  let report = $state<RepairReport | null>(null);

  function setPath(p: string) {
    path = p;
    report = null;
    output = hostJoin(hostDirname(p), `${stripArchiveExt(hostBasename(p))} (reparado).zip`);
  }

  onMount(() => {
    const h = (e: Event) => {
      ui.repairPath = null;
      setPath((e as CustomEvent<string>).detail);
      if (ui.demo === 'repair') void run();
    };
    if (ui.repairPath) {
      setPath(ui.repairPath);
      ui.repairPath = null;
    }
    window.addEventListener('astra:repair-path', h);
    return () => window.removeEventListener('astra:repair-path', h);
  });

  async function pick() {
    const r = await api.pickOpen({ title: t('repair.pick'), filters: [{ name: 'ZIP', extensions: ['zip'] }] });
    if (r?.[0]) setPath(r[0]);
  }

  async function chooseOutput() {
    const r = await api.pickSave({ title: t('dialogs.saveAs'), defaultPath: output, filters: [{ name: 'ZIP', extensions: ['zip'] }] });
    if (r) output = r;
  }

  async function run() {
    if (!path) return;
    busy = true;
    report = null;
    try {
      report = await jobs.run<RepairReport>(() => api.repairArchive(path!, output || undefined, keepDamaged), 'repair', hostBasename(path));
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      busy = false;
    }
  }
</script>

<ToolPage title={t('repair.title')} text={t('repair.text')} icon="wrench" tint="#ff9500">
  <div class="group">
    <FilePick {path} label={t('repair.pick')} onpick={pick} />
    {#if path}
      <div class="row">
        <span class="label">{t('repair.keepDamaged')}</span>
        <Toggle bind:checked={keepDamaged} label={t('repair.keepDamaged')} />
      </div>
      <div class="row">
        <label class="label" for="r-out">{t('repair.output')}</label>
        <input id="r-out" class="field out" bind:value={output} spellcheck="false" />
        <button type="button" class="btn" onclick={chooseOutput}>{t('common.choose')}</button>
      </div>
    {/if}
  </div>
  <div class="actions">
    <button type="button" class="btn lg primary" disabled={!path || busy} onclick={run}><Icon name="wrench" size={15} />{t('repair.run')}</button>
  </div>

  {#if report}
    <section class="group result">
      <div class="res-head">
        <span class="ok"><Icon name="checkCircle" size={22} /></span>
        <div>
          <strong>{t('repair.resultTitle', { count: report.recovered })}</strong>
          <span>{report.usedCentralDirectory ? t('repair.usedCentral') : t('repair.usedLocal')}</span>
        </div>
        <button type="button" class="btn" onclick={() => openArchive(report!.output)}>{t('repair.openResult')}</button>
      </div>
      <div class="row col">
        <span class="caption">{t('repair.damaged')}</span>
        {#if report.damaged.length}
          <ul>
            {#each report.damaged as d (d)}
              <li><Icon name="xCircle" size={14} />{d}</li>
            {/each}
          </ul>
        {:else}
          <span class="muted">{t('repair.noDamaged')}</span>
        {/if}
      </div>
    </section>
  {/if}
</ToolPage>

<style>
  .out {
    flex: 2;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
  .res-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px;
  }
  .res-head div {
    flex: 1;
    display: grid;
  }
  .res-head span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .ok {
    color: var(--success) !important;
  }
  .row.col {
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 4px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--danger);
    font-size: var(--fs-sm);
  }
  .muted {
    color: var(--text-2);
  }
</style>
