<script lang="ts">
  import Sheet from './Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import { ui, type BatchSheetState } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { t } from '../../i18n/index.svelte';
  import { api } from '../../api';
  import { extractBatch } from '../../stores/actions';
  import { extension, hostBasename, hostDirname } from '../../util/tree';

  let { state: st }: { state: BatchSheetState } = $props();

  // svelte-ignore state_referenced_locally
  let paths = $state<string[]>(st.paths);
  let mode = $state<'smart' | 'together'>('smart');
  let where = $state<'next' | 'pick'>('next');
  let dest = $state(settings.sys.downloads ?? settings.sys.desktop ?? '');

  async function choose() {
    const r = await api.pickOpen({ title: t('dialogs.chooseDest'), directory: true, defaultPath: dest });
    if (r?.[0]) {
      dest = r[0];
      where = 'pick';
    }
  }

  async function run() {
    const list = [...paths];
    const target = where === 'pick' ? dest : null;
    ui.sheet = null;
    await extractBatch(list, mode === 'together' && !target ? hostDirname(list[0]) : target, mode === 'smart');
  }
</script>

<Sheet title={t('batch.title', { count: paths.length })} subtitle={t('batch.subtitle')} width={540} onclose={() => (ui.sheet = null)}>
  {#snippet icon()}
    <div class="stack" aria-hidden="true">
      {#each paths.slice(0, 3) as p, i (p)}
        <span style:--i={i}><FileIcon kind="archive" size={34} ext={extension(p)} /></span>
      {/each}
    </div>
  {/snippet}

  <ul class="list">
    {#each paths as p (p)}
      <li>
        <FileIcon kind="archive" size={20} ext={extension(p)} />
        <span class="name truncate" title={p}>{hostBasename(p)}</span>
        <span class="dir truncate">{hostDirname(p)}</span>
        {#if paths.length > 1}
          <button type="button" class="rm" aria-label="{t('common.remove')} {hostBasename(p)}" onclick={() => (paths = paths.filter((x) => x !== p))}>
            <Icon name="close" size={10} stroke={2} />
          </button>
        {/if}
      </li>
    {/each}
  </ul>

  <div class="opts">
    <Segmented
      label={t('batch.smart')}
      stretch
      bind:value={mode}
      options={[
        { value: 'smart', label: t('batch.smart') },
        { value: 'together', label: t('batch.together') },
      ]}
    />
    <div class="where" role="radiogroup" aria-label={t('extract.destination')}>
      <button type="button" role="radio" aria-checked={where === 'next'} class="chip" class:on={where === 'next'} onclick={() => (where = 'next')}>
        <Icon name="archive" size={14} />{t('batch.nextTo')}
      </button>
      <button type="button" role="radio" aria-checked={where === 'pick'} class="chip" class:on={where === 'pick'} onclick={choose} title={dest}>
        <Icon name="folder" size={14} /><span class="truncate">{where === 'pick' && dest ? dest : t('common.choose')}</span>
      </button>
    </div>
  </div>

  {#snippet footer()}
    <span class="sp"></span>
    <button type="button" class="btn lg" onclick={() => (ui.sheet = null)}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" data-autofocus disabled={!paths.length} onclick={run}>
      <Icon name="extract" size={15} stroke={1.8} />{t('batch.run')}
    </button>
  {/snippet}
</Sheet>

<style>
  .stack {
    position: relative;
    width: 52px;
    height: 40px;
  }
  .stack span {
    position: absolute;
    left: calc(var(--i) * 8px);
    top: calc(var(--i) * 1px);
    z-index: calc(3 - var(--i));
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 210px;
    overflow-y: auto;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
  }
  .list li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: center;
    gap: 9px;
    height: 32px;
    padding: 0 6px;
    border-radius: 6px;
  }
  .list li:nth-child(even) {
    background: var(--zebra);
  }
  .name {
    font-weight: 500;
  }
  .dir {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .rm {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 0;
    border-radius: 50%;
    background: var(--fill-2);
    color: var(--text-2);
  }
  .opts {
    display: grid;
    gap: 10px;
    margin-top: 14px;
  }
  .where {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    max-width: 320px;
    height: 24px;
    padding: 0 10px 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--fill);
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .chip.on {
    background: var(--accent-tint);
    color: var(--accent-text);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .sp {
    flex: 1;
  }
</style>
