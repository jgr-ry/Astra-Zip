<script lang="ts">
  import ToolPage from './ToolPage.svelte';
  import FilePick from './FilePick.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { api, type TestReport } from '../../api';
  import { jobs } from '../../stores/jobs.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { ARCHIVE_FILTER, reportError } from '../../stores/actions';
  import { hostBasename } from '../../util/tree';
  import { openForTool } from './toolArchive';

  let path = $state<string | null>(archive.opened?.info.path ?? null);
  let busy = $state(false);
  let report = $state<TestReport | null>(null);

  async function pick() {
    const r = await api.pickOpen({ title: t('test.pick'), filters: ARCHIVE_FILTER() });
    if (r?.[0]) {
      path = r[0];
      report = null;
    }
  }

  async function run() {
    if (!path) return;
    busy = true;
    report = null;
    let release = () => {};
    try {
      const h = await openForTool(path);
      if (!h) return;
      release = h.release;
      report = await jobs.run<TestReport>(() => api.testArchive(h.opened.id), 'test', hostBasename(path!));
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      release();
      busy = false;
    }
  }
</script>

<ToolPage title={t('test.title')} text={t('test.text')} icon="test" tint="#34c759">
  <div class="group">
    <FilePick {path} label={t('test.pick')} onpick={pick} />
  </div>
  <div class="actions">
    <button type="button" class="btn lg primary" disabled={!path || busy} onclick={run}><Icon name="test" size={15} />{t('test.run')}</button>
  </div>
  {#if report}
    <section class="group">
      <div class="res" class:bad={report.failed.length}>
        <span class="ri"><Icon name={report.failed.length ? 'warning' : 'checkCircle'} size={28} /></span>
        <div>
          <strong>{report.failed.length ? t('test.failed', { count: report.failed.length }) : t('test.ok')}</strong>
          <span>{t('test.okText', { count: i18n.num(report.ok), size: i18n.size(report.bytes) })}</span>
        </div>
      </div>
      {#each report.failed as f (f.path)}
        <div class="row"><span class="label truncate">{f.path}</span><span class="err">{f.error}</span></div>
      {/each}
    </section>
  {/if}
</ToolPage>

<style>
  .actions {
    display: flex;
    justify-content: flex-end;
  }
  .res {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px;
  }
  .res div {
    display: grid;
  }
  .res strong {
    font-size: var(--fs-lg);
  }
  .res span:last-child {
    color: var(--text-2);
  }
  .ri {
    color: var(--success);
    display: grid;
  }
  .bad .ri {
    color: var(--danger);
  }
  .err {
    color: var(--danger);
    font-size: var(--fs-sm);
  }
</style>
