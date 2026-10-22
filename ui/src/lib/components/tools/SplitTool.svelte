<script lang="ts">
  import ToolPage from './ToolPage.svelte';
  import FilePick from './FilePick.svelte';
  import Icon from '../../icons/Icon.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import { api } from '../../api';
  import { jobs } from '../../stores/jobs.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { t } from '../../i18n/index.svelte';
  import { reportError } from '../../stores/actions';
  import { hostBasename } from '../../util/tree';

  let mode = $state<'split' | 'join'>('split');
  let file = $state<string | null>(null);
  let first = $state<string | null>(null);
  let preset = $state<'100' | '700' | '4000' | 'custom'>('700');
  let customMB = $state(250);
  let busy = $state(false);

  const size = $derived((preset === 'custom' ? Math.max(1, customMB) : Number(preset)) * 1_000_000);

  async function pickFile() {
    const r = await api.pickOpen({ title: t('split.pickFile') });
    if (r?.[0]) file = r[0];
  }
  async function pickFirst() {
    const r = await api.pickOpen({ title: t('split.pickFirst'), filters: [{ name: '.001', extensions: ['001'] }] });
    if (r?.[0]) first = r[0];
  }

  async function run() {
    busy = true;
    try {
      if (mode === 'split' && file) {
        const parts = await jobs.run<string[]>(() => api.splitFile(file!, size), 'split', hostBasename(file));
        const list = Array.isArray(parts) ? parts : [];
        toasts.success(t('toast.split', { count: list.length }), list[0] ? { label: t('common.showInFolder'), run: () => void api.revealPath(list[0]) } : undefined);
      } else if (mode === 'join' && first) {
        const out = await jobs.run<string>(() => api.joinFiles(first!), 'join', hostBasename(first));
        toasts.success(t('toast.joined'), typeof out === 'string' ? { label: t('common.showInFolder'), run: () => void api.revealPath(out) } : undefined);
      }
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      busy = false;
    }
  }
</script>

<ToolPage title={t('split.title')} text={t('split.text')} icon="scissors" tint="#ff2d55">
  <div class="mode">
    <Segmented
      label={t('split.title')}
      bind:value={mode}
      options={[
        { value: 'split', label: t('split.splitTab') },
        { value: 'join', label: t('split.joinTab') },
      ]}
    />
  </div>

  {#if mode === 'split'}
    <div class="group">
      <FilePick path={file} label={t('split.pickFile')} onpick={pickFile} />
      <div class="row">
        <span class="label">{t('split.partSize')}</span>
        <Segmented
          label={t('split.partSize')}
          size="sm"
          bind:value={preset}
          options={[
            { value: '100', label: '100 MB' },
            { value: '700', label: '700 MB' },
            { value: '4000', label: '4 GB', hint: 'FAT32' },
            { value: 'custom', label: t('compress.splitCustom') },
          ]}
        />
      </div>
      {#if preset === 'custom'}
        <div class="row">
          <span class="label"></span>
          <input class="field num" type="number" min="1" bind:value={customMB} aria-label={t('compress.splitCustom')} /> MB
        </div>
      {/if}
    </div>
    <div class="actions">
      <button type="button" class="btn lg primary" disabled={!file || busy} onclick={run}><Icon name="scissors" size={15} />{t('split.runSplit')}</button>
    </div>
  {:else}
    <div class="group">
      <FilePick path={first} label={t('split.pickFirst')} onpick={pickFirst} />
    </div>
    <p class="group-foot">{t('split.joinHint')}</p>
    <div class="actions">
      <button type="button" class="btn lg primary" disabled={!first || busy} onclick={run}><Icon name="link" size={15} />{t('split.runJoin')}</button>
    </div>
  {/if}
</ToolPage>

<style>
  .mode {
    display: flex;
  }
  .num {
    width: 90px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
