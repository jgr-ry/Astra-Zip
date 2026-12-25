<script lang="ts">
  import ToolPage from './ToolPage.svelte';
  import FilePick from './FilePick.svelte';
  import Icon from '../../icons/Icon.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Select from '../controls/Select.svelte';
  import PasswordField from '../controls/PasswordField.svelte';
  import { api, type CreateReport, type Format, type Level } from '../../api';
  import { jobs } from '../../stores/jobs.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { i18n, t, type MessageKey } from '../../i18n/index.svelte';
  import { ARCHIVE_FILTER, reportError } from '../../stores/actions';
  import { hostBasename, hostDirname, hostJoin, stripArchiveExt } from '../../util/tree';
  import { FORMAT_EXT, FORMAT_LABEL } from '../../util/filetypes';
  import { openForTool } from './toolArchive';

  const TARGETS: Format[] = ['zip', 'sevenZ', 'tarXz', 'tarZst', 'tarGz'];
  const LEVELS: Level[] = ['store', 'fastest', 'fast', 'normal', 'maximum', 'ultra'];

  let path = $state<string | null>(archive.opened?.info.path ?? null);
  let format = $state<Format>('sevenZ');
  let sfx = $state(false);
  const target = $derived(sfx ? 'sfx' : format);
  let level = $state<Level>(settings.value.defaultLevel);
  let password = $state('');
  let busy = $state(false);
  let outputEdited = $state<string | null>(null);

  const output = $derived(
    outputEdited ?? (path ? hostJoin(hostDirname(path), stripArchiveExt(hostBasename(path)) + (sfx ? '.exe' : FORMAT_EXT[format])) : ''),
  );

  async function pick() {
    const r = await api.pickOpen({ title: t('convert.pick'), filters: ARCHIVE_FILTER() });
    if (r?.[0]) {
      path = r[0];
      outputEdited = null;
    }
  }

  async function chooseOutput() {
    const r = await api.pickSave({ title: t('dialogs.saveAs'), defaultPath: output });
    if (r) outputEdited = r;
  }

  async function run() {
    if (!path) return;
    busy = true;
    let release = () => {};
    try {
      const h = await openForTool(path);
      if (!h) return;
      release = h.release;
      const s = settings.value;
      const report = await jobs.run<CreateReport>(
        () =>
          api.convertArchive(h.opened.id, {
            output,
            format,
            sources: [],
            level,
            zipMethod: level === 'store' ? 'store' : s.defaultZipMethod === 'zstd' ? 'zstd' : 'deflate',
            password: !sfx && password && (format === 'zip' || format === 'sevenZ') ? password : null,
            encryptNames: format === 'sevenZ' && !!password,
            solid: true,
            threads: s.threads,
            volumeSize: null,
            comment: '',
            exclude: [],
            smartStore: s.smartStore,
            deleteSources: false,
            rootFolder: null,
            overwrite: false,
            sfx,
            sfxStub: null,
          }),
        'convert',
        hostBasename(output),
      );
      toasts.success(t('toast.converted', { time: i18n.duration(report.elapsedMs) }), {
        label: t('common.showInFolder'),
        run: () => void api.revealPath(report.output),
      });
      if (report.warnings?.length) toasts.error(t('pending.warnings', { count: report.warnings.length }), report.warnings.slice(0, 3).join('\n'));
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      release();
      busy = false;
    }
  }
</script>

<ToolPage title={t('convert.title')} text={t('convert.text')} icon="convert" tint="#30b0c7">
  <div>
    <p class="group-title">{t('convert.source')}</p>
    <div class="group"><FilePick {path} label={t('convert.pick')} onpick={pick} /></div>
  </div>
  <div>
    <p class="group-title">{t('convert.target')}</p>
    <div class="group">
      <div class="row">
        <span class="label">{t('compress.format')}</span>
        <Segmented
          label={t('compress.format')}
          value={target}
          onchange={(v: string) => {
            sfx = v === 'sfx';
            format = v === 'sfx' ? 'zip' : (v as Format);
            outputEdited = null;
          }}
          options={[...TARGETS.map((f) => ({ value: f as string, label: FORMAT_LABEL[f] })), { value: 'sfx', label: t('convert.sfxTarget'), hint: t('compress.sfxHint') }]}
        />
      </div>
      <div class="row">
        <span class="label">{t('compress.level')}</span>
        <Select label={t('compress.level')} bind:value={level} minWidth={150} options={LEVELS.map((l) => ({ value: l, label: t(`compress.levels.${l}` as MessageKey) }))} />
      </div>
      {#if sfx}
        <div class="row"><span class="label"><small class="sfxnote">{t('compress.sfxHint')} {t('compress.sfxNoPassword')}</small></span></div>
      {:else if format === 'zip' || format === 'sevenZ'}
        <div class="row">
          <label class="label" for="cv-pw">{t('compress.password')}</label>
          <div class="pw"><PasswordField id="cv-pw" label={t('compress.password')} placeholder={t('compress.passwordPlaceholder')} bind:value={password} /></div>
        </div>
      {/if}
      <div class="row">
        <label class="label" for="cv-out">{t('convert.output')}</label>
        <input id="cv-out" class="field out" value={output} oninput={(e) => (outputEdited = e.currentTarget.value)} spellcheck="false" />
        <button type="button" class="btn" onclick={chooseOutput}>{t('common.choose')}</button>
      </div>
    </div>
  </div>
  <div class="actions">
    <button type="button" class="btn lg primary" disabled={!path || busy || !output} onclick={run}><Icon name="convert" size={15} />{t('convert.run')}</button>
  </div>
</ToolPage>

<style>
  .pw {
    width: 240px;
  }
  .sfxnote {
    margin: 0 !important;
  }
  .out {
    flex: 2;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
