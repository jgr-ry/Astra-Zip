<script lang="ts">
  import Sheet from './Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import PasswordField from '../controls/PasswordField.svelte';
  import TokenInput from '../controls/TokenInput.svelte';
  import { ui, type CompressSheetState } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { i18n, t, type MessageKey } from '../../i18n/index.svelte';
  import { api, type Format, type Level, type ZipMethod, type PathInfo } from '../../api';
  import { compress } from '../../stores/actions';
  import { hostBasename, hostDirname, hostJoin, stripArchiveExt } from '../../util/tree';
  import { FORMAT_EXT, FORMAT_LABEL, FORMAT_TINT, isSingleFileFormat, kindOfName } from '../../util/filetypes';
  import { passwordStrength, STRENGTH_KEYS } from '../../util/password';

  let { state: st }: { state: CompressSheetState } = $props();

  // svelte-ignore state_referenced_locally
  let sources = $state<PathInfo[]>(st.sources);
  const single = $derived(sources.length === 1 && !sources[0].isDir);

  const MULTI: Format[] = ['zip', 'sevenZ', 'tarXz', 'tarZst', 'tarGz'];
  const SINGLE: Format[] = ['gz', 'xz', 'bz2', 'zst'];
  const LEVELS: Level[] = ['store', 'fastest', 'fast', 'normal', 'maximum', 'ultra'];

  // svelte-ignore state_referenced_locally
  const initialFormat: Format = st.format ?? (MULTI.includes(settings.value.defaultFormat) ? settings.value.defaultFormat : 'zip');
  let format = $state<Format>(initialFormat);
  let level = $state<Level>(settings.value.defaultLevel);
  let zipMethod = $state<ZipMethod>(settings.value.defaultZipMethod === 'zstd' ? 'zstd' : 'deflate');
  let password = $state('');
  let confirm = $state('');
  let reveal = $state(false);
  let encryptNames = $state(true);
  let split = $state<'none' | '100' | '700' | '4000' | 'custom'>('none');
  let customMB = $state(250);
  let exclude = $state<string[]>(['*.tmp', 'Thumbs.db', '.DS_Store']);
  let smartStore = $state(settings.value.smartStore);
  let deleteSources = $state(false);
  let moveFiles = $state(false);
  let comment = $state('');
  let sfx = $state(false);
  let busy = $state(false);

  // name + location
  // svelte-ignore state_referenced_locally
  const firstSource = st.sources[0]?.path ?? '';
  // svelte-ignore state_referenced_locally
  let location = $state(st.output ? hostDirname(st.output) : hostDirname(firstSource) || settings.sys.desktop || settings.sys.home || '');
  // svelte-ignore state_referenced_locally
  let baseName = $state(
    st.output
      ? stripArchiveExt(hostBasename(st.output))
      : st.sources.length === 1
        ? stripArchiveExt(st.sources[0].name).replace(/\.[^.]+$/, (m) => (st.sources[0].isDir ? m : ''))
        : hostBasename(hostDirname(firstSource)) || 'Archivo',
  );

  // What we last filled in ourselves: a field the user has changed since is theirs.
  // svelte-ignore state_referenced_locally
  let suggested = { location, baseName };

  // ask the engine for a better suggestion (unique names, etc.)
  $effect(() => {
    if (st.output || !sources.length) return;
    const fmt = format;
    void api
      .suggestOutput(
        sources.map((s) => s.path),
        fmt,
      )
      .then((out) => {
        if (!out) return;
        const next = { location: hostDirname(out) || location, baseName: stripArchiveExt(hostBasename(out)) };
        if (location === suggested.location) location = next.location;
        if (baseName === suggested.baseName) baseName = next.baseName;
        suggested = next;
      })
      .catch(() => {});
  });

  // keep format valid when the source list changes
  $effect(() => {
    if (!single && isSingleFileFormat(format)) format = 'zip';
  });

  const isSfx = $derived(sfx && format === 'zip');
  const outExt = $derived(isSfx ? '.exe' : FORMAT_EXT[format]);
  const output = $derived(hostJoin(location, baseName.trim() + outExt));
  const totalSize = $derived(sources.reduce((s, x) => s + x.size, 0));
  const isZip = $derived(format === 'zip');
  const is7z = $derived(format === 'sevenZ');
  const supportsPassword = $derived((isZip || is7z) && !isSfx);
  const supportsSplit = $derived(!isSingleFileFormat(format) && !isSfx);
  const strength = $derived(passwordStrength(password));
  const mismatch = $derived(password !== '' && confirm !== '' && password !== confirm);
  const valid = $derived(
    baseName.trim() !== '' && location.trim() !== '' && sources.length > 0 && (!password || (confirm === password)) && (!isSingleFileFormat(format) || single),
  );

  const volumeSize = $derived(
    !supportsSplit || split === 'none' ? null : (split === 'custom' ? Math.max(1, customMB) : Number(split)) * 1_000_000,
  );

  const FORMAT_HINT: Partial<Record<Format, MessageKey>> = {
    zip: 'compress.formats.zip',
    sevenZ: 'compress.formats.sevenZ',
    tarXz: 'compress.formats.tarXz',
    tarZst: 'compress.formats.tarZst',
    tarGz: 'compress.formats.tarGz',
    gz: 'compress.formats.gz',
    xz: 'compress.formats.xz',
    bz2: 'compress.formats.bz2',
    zst: 'compress.formats.zst',
  };

  async function chooseLocation() {
    const r = await api.pickOpen({ title: t('dialogs.chooseFolder'), directory: true, defaultPath: location });
    if (r?.[0]) location = r[0];
  }

  async function addMore() {
    const r = await api.pickOpen({ title: t('dialogs.chooseFiles'), multiple: true });
    if (!r?.length) return;
    const info = await api.pathInfo(r).catch(() => [] as PathInfo[]);
    const seen = new Set(sources.map((s) => s.path));
    sources = [...sources, ...info.filter((i) => !seen.has(i.path))];
  }

  async function submit() {
    if (!valid || busy) return;
    busy = true;
    const opts = {
      output,
      format,
      sources: sources.map((s) => s.path),
      level,
      zipMethod: level === 'store' ? ('store' as const) : isZip ? zipMethod : ('deflate' as const),
      password: supportsPassword && password ? password : null,
      encryptNames: is7z && !!password && encryptNames,
      solid: true,
      threads: settings.value.threads,
      volumeSize,
      comment: isZip || is7z ? comment : '',
      exclude,
      smartStore,
      deleteSources: deleteSources && !(isZip && moveFiles),
      moveFiles: isZip && moveFiles,
      rootFolder: null,
      overwrite: false,
      sfx: isSfx,
      sfxStub: null,
    };
    ui.sheet = null;
    await compress(opts);
  }

  const levelIndex = $derived(LEVELS.indexOf(level));
</script>

<Sheet
  title={sources.length ? t('compress.titleWith', { count: sources.length, name: sources[0]?.name ?? '' }) : t('compress.title')}
  width={640}
  onclose={() => (ui.sheet = null)}
>
  {#snippet icon()}
    <div class="sheet-ico"><Icon name="compress" size={22} stroke={1.7} /></div>
  {/snippet}

  <form
    class="form"
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <!-- name + location -->
    <div class="two">
      <div class="grp">
        <label class="lbl" for="c-name">{t('compress.name')}</label>
        <div class="name-field">
          <input id="c-name" class="field" bind:value={baseName} spellcheck="false" class:invalid={!baseName.trim()} />
          <span class="ext" class:exe={isSfx}>{outExt}</span>
        </div>
      </div>
      <div class="grp">
        <label class="lbl" for="c-loc">{t('compress.location')}</label>
        <div class="dest">
          <input id="c-loc" class="field" bind:value={location} spellcheck="false" title={location} />
          <button type="button" class="btn" onclick={chooseLocation}>{t('common.choose')}</button>
        </div>
      </div>
    </div>

    <!-- format -->
    <div class="grp">
      <span class="lbl" id="fmt-l">{t('compress.format')}</span>
      <div class="formats" role="radiogroup" aria-labelledby="fmt-l">
        {#each MULTI as f (f)}
          <button
            type="button"
            role="radio"
            aria-checked={format === f}
            class="fmt"
            style:--tint={FORMAT_TINT[f]}
            onclick={() => (format = f)}
          >
            <span class="fmt-badge">{FORMAT_LABEL[f]}</span>
            <span class="fmt-hint">{t(FORMAT_HINT[f]!)}</span>
            {#if format === f}<span class="fmt-check"><Icon name="check" size={11} stroke={2.4} /></span>{/if}
          </button>
        {/each}
      </div>
      {#if single}
        <div class="singles" role="radiogroup" aria-label={t('compress.singleOnly')}>
          <span class="caption">{t('compress.singleOnly')}:</span>
          {#each SINGLE as f (f)}
            <button type="button" role="radio" aria-checked={format === f} class="chip" class:on={format === f} title={t(FORMAT_HINT[f]!)} onclick={() => (format = f)}>
              {FORMAT_LABEL[f]}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <!-- level -->
    <div class="grp">
      <div class="lbl-row">
        <label class="lbl" for="c-level">{t('compress.level')}</label>
        <span class="level-name">{t(`compress.levels.${level}` as MessageKey)}</span>
      </div>
      <div class="slider" style:--p={levelIndex / (LEVELS.length - 1)}>
        <input
          id="c-level"
          type="range"
          min="0"
          max={LEVELS.length - 1}
          step="1"
          value={levelIndex}
          oninput={(e) => (level = LEVELS[Number(e.currentTarget.value)])}
          aria-valuetext={t(`compress.levels.${level}` as MessageKey)}
        />
        <div class="ticks" aria-hidden="true">
          {#each LEVELS as l, i (l)}
            <span class:on={i <= levelIndex}></span>
          {/each}
        </div>
        <div class="tick-labels" aria-hidden="true">
          <span>{t('compress.levels.store')}</span>
          <span>{t('compress.levels.ultra')}</span>
        </div>
      </div>
      <p class="hint">{t(`compress.levelHint.${level}` as MessageKey)}</p>
    </div>

    {#if isZip}
      <div class="sfx" class:on={isSfx}>
        <span class="sfx-ico" aria-hidden="true"><FileIcon kind="exe" size={30} ext="exe" sfx /></span>
        <span class="sfx-text">
          <strong>{t('compress.sfx')}</strong>
          <small>{t('compress.sfxHint')}</small>
        </span>
        <Toggle bind:checked={sfx} label={t('compress.sfx')} />
      </div>
    {/if}

    {#if isZip && level !== 'store'}
      <div class="grp">
        <span class="lbl">{t('compress.method')}</span>
        <div class="methods" role="radiogroup" aria-label={t('compress.method')}>
          {#each [{ v: 'deflate' as const, l: t('compress.methods.deflate'), h: t('compress.methods.deflateHint') }, { v: 'zstd' as const, l: t('compress.methods.zstd'), h: t('compress.methods.zstdHint') }] as m (m.v)}
            <button type="button" role="radio" aria-checked={zipMethod === m.v} class="method" onclick={() => (zipMethod = m.v)}>
              <span class="radio" aria-hidden="true"></span>
              <span><strong>{m.l}</strong><small>{m.h}</small></span>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <!-- security -->
    {#if isSfx}
      <div class="grp">
        <span class="lbl">{t('compress.security')}</span>
        <div class="group">
          <div class="row note"><Icon name="lock" size={14} /><small>{t('compress.sfxNoPassword')}</small></div>
          <div class="row note"><Icon name="scissors" size={14} /><small>{t('compress.sfxNoSplit')}</small></div>
        </div>
      </div>
    {:else if supportsPassword}
      <div class="grp">
        <span class="lbl">{t('compress.security')}</span>
        <div class="group">
          <div class="row pwrow">
            <label class="rl" for="c-pw">{t('compress.password')}</label>
            <div class="pwcol">
              <PasswordField id="c-pw" label={t('compress.password')} placeholder={t('compress.passwordPlaceholder')} bind:value={password} bind:reveal />
              {#if password}
                <div class="meter" data-s={strength} aria-live="polite">
                  <span class="bars"><i></i><i></i><i></i><i></i></span>
                  <span class="mtext">{t(`compress.strength.${STRENGTH_KEYS[strength]}` as MessageKey)}</span>
                </div>
              {/if}
            </div>
          </div>
          {#if password}
            <div class="row pwrow">
              <label class="rl" for="c-pw2">{t('compress.confirm')}</label>
              <div class="pwcol">
                <PasswordField id="c-pw2" label={t('compress.confirm')} placeholder={t('compress.confirmPlaceholder')} bind:value={confirm} bind:reveal invalid={mismatch} />
                {#if mismatch}<span class="err">{t('compress.mismatch')}</span>{/if}
              </div>
            </div>
            {#if is7z}
              <div class="row">
                <span class="label">{t('compress.encryptNames')}<small>{t('compress.encryptNamesHint')}</small></span>
                <Toggle bind:checked={encryptNames} label={t('compress.encryptNames')} />
              </div>
            {:else}
              <div class="row note"><Icon name="lock" size={14} /><small>{t('compress.zipCryptoNote')}</small></div>
            {/if}
          {/if}
        </div>
      </div>
    {/if}

    <!-- options -->
    <div class="grp">
      <span class="lbl">{t('compress.options')}</span>
      <div class="group">
        {#if supportsSplit}
          <div class="row wrap">
            <span class="label">{t('compress.split')}</span>
            <div class="split">
              <Segmented
                label={t('compress.split')}
                size="sm"
                bind:value={split}
                options={[
                  { value: 'none', label: t('compress.splitNone') },
                  { value: '100', label: '100 MB' },
                  { value: '700', label: '700 MB' },
                  { value: '4000', label: '4 GB', hint: 'FAT32' },
                  { value: 'custom', label: t('compress.splitCustom') },
                ]}
              />
              {#if split === 'custom'}
                <span class="custom">
                  <input class="field num" type="number" min="1" bind:value={customMB} aria-label={t('compress.splitCustom')} />
                  {t('compress.splitCustomUnit')}
                </span>
              {/if}
            </div>
          </div>
        {/if}
        <div class="row">
          <span class="label">{t('compress.smartStore')}<small>{t('compress.smartStoreHint')}</small></span>
          <Toggle bind:checked={smartStore} label={t('compress.smartStore')} />
        </div>
        <div class="row col">
          <span class="label">{t('compress.exclude')}</span>
          <TokenInput
            bind:tokens={exclude}
            label={t('compress.exclude')}
            placeholder={t('compress.excludePlaceholder')}
            suggestions={['node_modules', '.git', '*.log', '__pycache__', 'desktop.ini']}
          />
        </div>
        {#if isZip || is7z}
          <div class="row col">
            <label class="label" for="c-comment">{t('compress.comment')}</label>
            <textarea id="c-comment" class="field" rows="2" bind:value={comment} placeholder={t('compress.commentPlaceholder')}></textarea>
          </div>
        {/if}
        <div class="row">
          <span class="label">
            {t('compress.moveFiles')}
            <small>{isZip ? t('compress.moveFilesHint') : t('compress.moveFilesZipOnly')}</small>
          </span>
          <Toggle checked={isZip && moveFiles} disabled={!isZip} label={t('compress.moveFiles')} onchange={(v: boolean) => (moveFiles = v)} />
        </div>
        {#if !(isZip && moveFiles)}
        <div class="row">
          <span class="label" class:danger={deleteSources}>
            {t('compress.deleteSources')}
            {#if deleteSources}<small class="warn"><Icon name="warning" size={12} />{t('compress.deleteSourcesWarn')}</small>{/if}
          </span>
          <Toggle bind:checked={deleteSources} label={t('compress.deleteSources')} />
        </div>
        {/if}
      </div>
    </div>

    <!-- sources -->
    <div class="grp">
      <div class="lbl-row">
        <span class="lbl">{t('compress.sources')}</span>
        <button type="button" class="btn plain sm" onclick={addMore}><Icon name="plus" size={12} stroke={2} />{t('compress.addMore')}</button>
      </div>
      <ul class="sources">
        {#each sources as s (s.path)}
          <li>
            <FileIcon kind={kindOfName(s.name, s.isDir)} size={18} />
            <span class="truncate" title={s.path}>{s.name}</span>
            <span class="sz tnum">{i18n.size(s.size)}</span>
            {#if sources.length > 1}
              <button type="button" class="rm" aria-label="{t('common.remove')} {s.name}" onclick={() => (sources = sources.filter((x) => x.path !== s.path))}>
                <Icon name="close" size={11} stroke={2} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  </form>

  {#snippet footer()}
    <span class="summary">
      <FileIcon kind="archive" size={18} ext={outExt.slice(1)} sfx={isSfx} />
      <span class="truncate">
        {t('compress.summary', { items: t('common.items', { count: sources.length }), size: i18n.size(totalSize) })}
      </span>
    </span>
    <button type="button" class="btn lg" onclick={() => (ui.sheet = null)}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" disabled={!valid || busy} onclick={submit}>
      <Icon name="compress" size={15} stroke={1.8} />{t('compress.submit')}
    </button>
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
    background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 80%, white), var(--accent));
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.35);
  }
  .form {
    display: grid;
    gap: 18px;
  }
  .two {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr);
    gap: 12px;
  }
  .grp {
    display: grid;
    gap: 7px;
    min-width: 0;
  }
  .lbl {
    font-weight: 600;
  }
  .lbl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .name-field {
    position: relative;
    display: flex;
  }
  .name-field input {
    flex: 1;
    padding-right: 64px;
    min-width: 0;
  }
  .ext.exe {
    color: var(--accent-text);
    font-weight: 600;
  }
  .sfx {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    transition:
      box-shadow var(--dur-1),
      background var(--dur-1);
  }
  .sfx.on {
    background: color-mix(in srgb, var(--accent) 6%, var(--bg-group));
    box-shadow: 0 0 0 1.5px var(--accent);
  }
  .sfx-ico {
    display: grid;
    flex: none;
  }
  .sfx-text {
    flex: 1;
    display: grid;
    min-width: 0;
  }
  .sfx-text strong {
    font-weight: 600;
  }
  .sfx-text small {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .ext {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-3);
    pointer-events: none;
  }
  .dest {
    display: flex;
    gap: 8px;
  }
  .dest input {
    flex: 1;
    min-width: 0;
  }

  .formats {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 8px;
  }
  .fmt {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 10px 10px 11px;
    border: 0;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    text-align: left;
    transition:
      box-shadow var(--dur-1),
      background var(--dur-1);
    min-width: 0;
  }
  .fmt:hover {
    background: var(--control-hover);
  }
  .fmt[aria-checked='true'] {
    box-shadow:
      0 0 0 2px var(--accent),
      0 2px 8px color-mix(in srgb, var(--accent) 18%, transparent);
    background: color-mix(in srgb, var(--accent) 5%, var(--bg-group));
  }
  .fmt:focus-visible {
    box-shadow: 0 0 0 3px var(--focus);
  }
  .fmt-badge {
    padding: 2px 6px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--tint) 14%, transparent);
    color: var(--tint);
    font-size: 11px;
    font-weight: 750;
    letter-spacing: 0.02em;
  }
  :global([data-theme='dark']) .fmt-badge {
    color: color-mix(in srgb, var(--tint) 60%, white);
  }
  .fmt-hint {
    font-size: var(--fs-sm);
    color: var(--text-2);
    line-height: 1.3;
  }
  .fmt-check {
    position: absolute;
    top: 8px;
    right: 8px;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
  }
  .singles {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .chip {
    height: 22px;
    padding: 0 9px;
    border: 0;
    border-radius: 999px;
    background: var(--fill);
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 600;
  }
  .chip.on {
    background: var(--accent);
    color: var(--on-accent);
  }

  /* level slider */
  .level-name {
    color: var(--accent-text);
    font-weight: 600;
  }
  .slider {
    position: relative;
    padding: 4px 0 0;
  }
  .slider input {
    -webkit-appearance: none;
    appearance: none;
    position: relative;
    z-index: 2;
    width: 100%;
    height: 22px;
    margin: 0;
    background: transparent;
  }
  .slider input::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) calc(var(--p) * 100%), var(--fill-3) calc(var(--p) * 100%));
  }
  .slider input::-moz-range-track {
    height: 4px;
    border-radius: 2px;
    background: var(--fill-3);
  }
  .slider input::-moz-range-progress {
    height: 4px;
    border-radius: 2px;
    background: var(--accent);
  }
  .slider input::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 20px;
    height: 20px;
    margin-top: -8px;
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 1px 3px rgba(0, 0, 0, 0.3),
      0 0 0 0.5px rgba(0, 0, 0, 0.12);
    transition: transform var(--dur-1);
  }
  .slider input::-moz-range-thumb {
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 1px 3px rgba(0, 0, 0, 0.3),
      0 0 0 0.5px rgba(0, 0, 0, 0.12);
  }
  .slider input:active::-webkit-slider-thumb {
    transform: scale(1.08);
  }
  .slider input:focus-visible {
    box-shadow: none;
  }
  .slider input:focus-visible::-webkit-slider-thumb {
    box-shadow:
      0 1px 3px rgba(0, 0, 0, 0.3),
      0 0 0 3px var(--focus);
  }
  .ticks {
    position: absolute;
    left: 10px;
    right: 10px;
    top: 13px;
    display: flex;
    justify-content: space-between;
    pointer-events: none;
    z-index: 1;
  }
  .ticks span {
    width: 2px;
    height: 10px;
    margin-top: 6px;
    border-radius: 1px;
    background: var(--fill-3);
  }
  .tick-labels {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    font-size: var(--fs-xs);
    color: var(--text-3);
  }
  .hint {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }

  .methods {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .method {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 9px 11px;
    border: 0;
    border-radius: 9px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    text-align: left;
  }
  .method[aria-checked='true'] {
    box-shadow: 0 0 0 1.5px var(--accent);
  }
  .method strong {
    display: block;
    font-weight: 550;
  }
  .method small {
    display: block;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .radio {
    flex: none;
    width: 14px;
    height: 14px;
    margin-top: 1px;
    border-radius: 50%;
    background: var(--control);
    box-shadow: inset 0 0 0 0.5px var(--field-border);
  }
  .method[aria-checked='true'] .radio {
    background: var(--accent);
    box-shadow: inset 0 0 0 4px var(--accent), inset 0 0 0 7px #fff;
  }

  .pwrow {
    align-items: flex-start;
  }
  .rl {
    width: 92px;
    flex: none;
    padding-top: 4px;
  }
  .pwcol {
    flex: 1;
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  .meter {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .bars {
    display: flex;
    gap: 3px;
  }
  .bars i {
    width: 28px;
    height: 4px;
    border-radius: 2px;
    background: var(--fill-2);
    transition: background var(--dur-2);
  }
  .meter[data-s='1'] .bars i:nth-child(-n + 1) {
    background: var(--red);
  }
  .meter[data-s='2'] .bars i:nth-child(-n + 2) {
    background: var(--orange);
  }
  .meter[data-s='3'] .bars i:nth-child(-n + 3) {
    background: var(--yellow);
  }
  .meter[data-s='4'] .bars i {
    background: var(--green);
  }
  .mtext {
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .err {
    color: var(--danger);
    font-size: var(--fs-sm);
  }
  .note {
    gap: 6px;
    color: var(--text-2);
    min-height: 32px;
  }

  .row.wrap {
    flex-wrap: wrap;
  }
  .row.col {
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .row.col .label {
    flex: none;
  }
  .split {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .custom {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--text-2);
  }
  .num {
    width: 74px;
    height: 22px;
  }
  .label.danger {
    color: var(--danger);
  }
  .warn {
    display: flex !important;
    align-items: center;
    gap: 4px;
    color: var(--warning-text) !important;
  }

  .sources {
    list-style: none;
    margin: 0;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    max-height: 132px;
    overflow-y: auto;
  }
  .sources li {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 6px;
    border-radius: 6px;
  }
  .sources li:nth-child(even) {
    background: var(--zebra);
  }
  .sources .truncate {
    flex: 1;
  }
  .sz {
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
  .rm:hover {
    background: var(--fill-3);
    color: var(--text);
  }

  .summary {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--text-2);
  }

  @media (max-width: 700px) {
    .two {
      grid-template-columns: 1fr;
    }
    .formats {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
</style>
