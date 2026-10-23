<script lang="ts">
  import { onMount } from 'svelte';
  import ToolPage from './ToolPage.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { api, type FindReport, type FoundItem } from '../../api';
  import { jobs, fraction } from '../../stores/jobs.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { openArchive, reportError } from '../../stores/actions';
  import { kindOfName } from '../../util/filetypes';
  import { dirname, extension, hostBasename, hostDirname } from '../../util/tree';

  // keep the last search when coming back to the page
  const memo = (globalThis as unknown as { __astraFind?: { root: string; pattern: string; recursive: boolean; report: FindReport | null } }).__astraFind ?? {
    root: '',
    pattern: '',
    recursive: true,
    report: null,
  };
  (globalThis as unknown as { __astraFind: typeof memo }).__astraFind = memo;

  let root = $state(memo.root || settings.sys.documents || settings.sys.home || '');
  let pattern = $state(memo.pattern);
  let recursive = $state(memo.recursive);
  let report = $state<FindReport | null>(memo.report);
  let jobId = $state<number | null>(null);
  let selected = $state<number | null>(null);
  let input = $state<HTMLInputElement>();

  const job = $derived(jobId === null ? null : jobs.get(jobId));
  const running = $derived(jobId !== null);

  $effect(() => {
    memo.root = root;
    memo.pattern = pattern;
    memo.recursive = recursive;
    memo.report = report;
  });

  async function pick() {
    const r = await api.pickOpen({ title: t('find.pickFolder'), directory: true, defaultPath: root });
    if (r?.[0]) root = r[0];
  }

  async function run() {
    if (!root.trim() || !pattern.trim() || running) return;
    report = null;
    selected = null;
    try {
      const id = await api.findInArchives(root.trim(), pattern.trim(), recursive);
      jobId = id;
      report = await jobs.track<FindReport>(id, 'find', hostBasename(root), { silent: true });
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      jobId = null;
    }
  }

  async function openFound(f: FoundItem) {
    if (await openArchive(f.archive)) {
      const dir = dirname(f.path);
      if (dir) archive.navigate(dir);
      archive.select(f.path, 'single');
    }
  }

  onMount(() => {
    if (ui.demo === 'find') {
      pattern = '*.pdf';
      queueMicrotask(() => void run());
    } else input?.focus();
    // Leaving the tool stops its search: nothing would show the result.
    return () => {
      if (jobId !== null) void jobs.cancel(jobId);
    };
  });

  const shortArchiveDir = (p: string) => {
    const d = hostDirname(p);
    const r = root.replace(/[\\/]+$/, '');
    return d.toLowerCase().startsWith(r.toLowerCase()) ? '.' + d.slice(r.length) : d;
  };
</script>

<ToolPage title={t('find.title')} text={t('find.text')} icon="findDoc" tint="#0a84ff" wide>
  <form
    class="group"
    onsubmit={(e) => {
      e.preventDefault();
      void run();
    }}
  >
    <div class="row">
      <label class="label" for="f-root">{t('find.folder')}</label>
      <input id="f-root" class="field grow" bind:value={root} spellcheck="false" title={root} />
      <button type="button" class="btn" onclick={pick}>{t('common.choose')}</button>
    </div>
    <div class="row">
      <label class="label" for="f-pat">{t('find.pattern')}<small>{t('find.patternHint')}</small></label>
      <input id="f-pat" class="field grow mono-ish" bind:this={input} bind:value={pattern} placeholder={t('find.patternPlaceholder')} spellcheck="false" />
    </div>
    <div class="row">
      <span class="label">{t('find.recursive')}</span>
      <Toggle bind:checked={recursive} label={t('find.recursive')} />
    </div>
  </form>

  <div class="actions">
    {#if running}
      <div class="live">
        <span class="spin" aria-hidden="true"></span>
        <span class="truncate">{t('find.searching')} {job?.progress?.current ?? ''}</span>
        <span class="bar"><i style:transform="scaleX({fraction(job?.progress ?? null)})"></i></span>
      </div>
      <button type="button" class="btn lg" onclick={() => jobId !== null && jobs.cancel(jobId)}>{t('find.stop')}</button>
    {:else}
      <span class="sp"></span>
      <button type="button" class="btn lg primary" disabled={!root.trim() || !pattern.trim()} onclick={run}>
        <Icon name="search" size={15} />{t('find.run')}
      </button>
    {/if}
  </div>

  {#if report}
    <section class="results">
      <div class="res-head">
        <strong>{t('find.results', { count: report.found.length })}</strong>
        <span>{t('find.searched', { count: report.archivesSearched })}</span>
        {#if report.skipped.length}
          <span class="skipped" title={report.skipped.join('\n')}><Icon name="warning" size={12} />{t('find.skipped', { count: report.skipped.length })}</span>
        {/if}
        <span class="sp"></span>
        {#if report.found.length}<span class="hint">{t('find.openHint')}</span>{/if}
      </div>
      {#if report.found.length}
        <div class="table group" role="grid" aria-label={t('find.title')}>
          <div class="tr head" role="row">
            <span role="columnheader">{t('find.colPath')}</span>
            <span role="columnheader">{t('find.colArchive')}</span>
            <span role="columnheader" class="r">{t('find.colSize')}</span>
            <span role="columnheader">{t('find.colDate')}</span>
          </div>
          {#each report.found as f, i (f.archive + f.path)}
            <div
              class="tr"
              class:sel={selected === i}
              role="row"
              tabindex="0"
              aria-selected={selected === i}
              onclick={() => (selected = i)}
              ondblclick={() => openFound(f)}
              onkeydown={(e) => {
                if (e.key === 'Enter') void openFound(f);
                else if (e.key === 'ArrowDown') (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
                else if (e.key === 'ArrowUp') (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
              }}
              onfocus={() => (selected = i)}
            >
              <span class="c-path" role="gridcell">
                <FileIcon kind={kindOfName(f.path)} size={17} ext={extension(f.path)} />
                <span class="truncate" title={f.path}>
                  {#if dirname(f.path)}<span class="dir">{dirname(f.path)}/</span>{/if}{f.path.split('/').pop()}
                </span>
              </span>
              <span class="c-arc" role="gridcell" title={f.archive}>
                <FileIcon kind="archive" size={15} ext={extension(f.archive)} />
                <span class="truncate">{hostBasename(f.archive)}</span>
                {#if shortArchiveDir(f.archive) !== '.'}<span class="adir truncate">{shortArchiveDir(f.archive)}</span>{/if}
              </span>
              <span class="r tnum" role="gridcell">{i18n.size(f.size)}</span>
              <span class="d" role="gridcell">{i18n.date(f.modified)}</span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty group">
          <Icon name="search" size={26} stroke={1.4} />
          <div><strong>{t('find.empty')}</strong><span>{t('find.emptyHint')}</span></div>
        </div>
      {/if}
    </section>
  {/if}
</ToolPage>

<style>
  .grow {
    flex: 2;
    min-width: 0;
  }
  .row .label {
    flex: 0 0 150px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .sp {
    flex: 1;
  }
  .live {
    flex: 1;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 6px 10px;
    min-width: 0;
    color: var(--text-2);
  }
  .live .bar {
    grid-column: 1 / -1;
    height: 4px;
    border-radius: 2px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .live .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 140ms linear;
  }
  .spin {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--fill-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .results {
    display: grid;
    gap: 8px;
  }
  .res-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 0 2px;
    color: var(--text-2);
  }
  .res-head strong {
    color: var(--text);
    font-size: var(--fs-md);
  }
  .skipped {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--warning-text);
    font-size: var(--fs-sm);
  }
  .hint {
    font-size: var(--fs-sm);
    color: var(--text-3);
  }
  .table {
    padding: 4px;
  }
  .tr {
    display: grid;
    grid-template-columns: minmax(0, 1.5fr) minmax(0, 1.3fr) 84px 150px;
    align-items: center;
    gap: 12px;
    height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    outline: none;
  }
  .tr:not(.head):nth-child(odd) {
    background: var(--zebra);
  }
  .tr.head {
    height: 26px;
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 500;
    border-radius: 0;
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep);
    margin-bottom: 2px;
  }
  .tr.sel {
    background: var(--sel-inactive);
  }
  .tr.sel:focus {
    background: var(--accent-sel);
    color: #fff;
  }
  .tr.sel:focus .dir,
  .tr.sel:focus .adir,
  .tr.sel:focus .r,
  .tr.sel:focus .d {
    color: rgba(255, 255, 255, 0.8);
  }
  .c-path,
  .c-arc {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .dir {
    color: var(--text-3);
  }
  .c-arc > .truncate:not(.adir) {
    flex: 0 1 auto;
    flex-shrink: 1;
  }
  .adir {
    flex: 1 1 0;
    flex-shrink: 50;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .r {
    text-align: right;
    color: var(--text-2);
  }
  .d {
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px;
    color: var(--text-3);
  }
  .empty div {
    display: grid;
  }
  .empty strong {
    color: var(--text);
  }
  .empty span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
</style>
