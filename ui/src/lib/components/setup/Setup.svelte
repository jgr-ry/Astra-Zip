<script lang="ts">
  import { fade, fly, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import WindowControls from '../chrome/WindowControls.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { i18n, NATIVE_NAMES, t, type MessageKey } from '../../i18n/index.svelte';
  import type { Accent, Format, Language, Settings as S } from '../../api';
  import { FORMAT_EXT, FORMAT_LABEL } from '../../util/filetypes';

  const ASSOC: Format[] = ['zip', 'sevenZ', 'rar', 'tar', 'tarGz', 'tarXz', 'tarBz2', 'tarZst', 'gz', 'xz', 'bz2', 'zst', 'iso', 'cab', 'arj', 'lzh', 'z', 'lz', 'uue'];
  // Disc images open in Windows (it mounts them) unless ticked.
  const ASSOC_DEFAULT: Format[] = ASSOC.filter((f) => f !== 'iso');
  const ACCENTS: { id: Accent; color: string }[] = [
    { id: 'blue', color: '#007aff' },
    { id: 'purple', color: '#953d96' },
    { id: 'pink', color: '#e0408f' },
    { id: 'red', color: '#e0383e' },
    { id: 'orange', color: '#f7821b' },
    { id: 'yellow', color: '#ffc600' },
    { id: 'green', color: '#62ba46' },
    { id: 'graphite', color: '#8c8c8c' },
  ];

  type Step = 'language' | 'look' | 'integration' | 'updates' | 'done';
  const windows = $derived(settings.sys.os === 'windows' && settings.shell.supported);
  const steps = $derived<Step[]>(windows ? ['language', 'look', 'integration', 'updates', 'done'] : ['language', 'look', 'updates', 'done']);

  let index = $state(ui.demo === 'setup-integration' ? 2 : ui.demo === 'setup-look' ? 1 : ui.demo === 'setup-updates' ? 3 : ui.demo === 'setup-done' ? 4 : 0);
  let dir = $state(1);
  const step = $derived(steps[Math.min(index, steps.length - 1)]);

  // integration choices are applied on finish (or on leaving the step)
  let contextMenu = $state(true);
  let assoc = $state<Format[]>([...ASSOC_DEFAULT]);
  let defaultApp = $state(true);
  let checkUpdates = $state(settings.value.checkUpdates);

  const systemName = $derived(NATIVE_NAMES[i18n.system]);
  const langOptions = $derived<[Language, string][]>([
    ['system', t('setup.systemLanguage', { name: systemName })],
    ...(settings.languages.available.map(([c, n]) => [c, n]) as [Language, string][]),
  ]);

  const set = <K extends keyof S>(k: K, v: S[K]) => void settings.update({ [k]: v } as Partial<S>);

  function go(d: number) {
    dir = d;
    if (step === 'integration' && d > 0) void settings.updateShell(contextMenu, assoc);
    index = Math.max(0, Math.min(steps.length - 1, index + d));
  }

  async function finish(skipped: boolean) {
    if (!skipped && windows && step !== 'done') await settings.updateShell(contextMenu, assoc);
    if (!skipped && windows && defaultApp) await settings.makeDefault();
    await settings.update({ setupDone: true, checkUpdates });
    ui.setup = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      void finish(true);
    }
  }

  const STEP_ICON: Record<Step, { icon: 'globe' | 'paint' | 'windows' | 'arrowDownCircle' | 'checkCircle'; tint: string }> = {
    language: { icon: 'globe', tint: '#0a84ff' },
    look: { icon: 'paint', tint: '#bf5af2' },
    integration: { icon: 'windows', tint: '#30b0c7' },
    updates: { icon: 'arrowDownCircle', tint: '#34c759' },
    done: { icon: 'checkCircle', tint: '#5b45e0' },
  };
  const TITLE: Record<Step, MessageKey> = {
    language: 'setup.languageTitle',
    look: 'setup.lookTitle',
    integration: 'setup.integrationTitle',
    updates: 'setup.updatesTitle',
    done: 'setup.doneTitle',
  };
  const TEXT: Record<Step, MessageKey> = {
    language: 'setup.languageText',
    look: 'setup.lookText',
    integration: 'setup.integrationText',
    updates: 'setup.updatesText',
    done: 'setup.doneText',
  };
</script>

<svelte:window {onkeydown} />

<div class="setup" role="dialog" aria-modal="true" aria-label={t('setup.welcomeTitle')} transition:fade={{ duration: 200 }}>
  <div class="bar" data-tauri-drag-region>
    <span class="sp" data-tauri-drag-region></span>
    {#if settings.sys.os !== 'macos'}<WindowControls />{/if}
  </div>

  <div class="card" in:scale={{ start: 0.96, duration: 360, easing: cubicOut }}>
    <aside class="side">
      <div class="brand">
        <img src="/icon.svg" alt="" width="64" height="64" />
        <h1>{t('setup.welcomeTitle')}</h1>
        <p>{t('setup.welcomeText')}</p>
      </div>
      <ol class="steps">
        {#each steps as s, i (s)}
          <li class:active={i === index} class:done={i < index}>
            <span class="dot">
              {#if i < index}<Icon name="check" size={11} stroke={2.4} />{:else}{i + 1}{/if}
            </span>
            <span class="truncate">{t(TITLE[s])}</span>
          </li>
        {/each}
      </ol>
    </aside>

    <section class="main">
      {#key step}
        <div class="pane" in:fly={{ x: 24 * dir, duration: 280, easing: cubicOut }}>
          <header>
            <span class="ico" style:--tint={STEP_ICON[step].tint}><Icon name={STEP_ICON[step].icon} size={22} stroke={1.7} /></span>
            <div>
              <span class="caption">{t('setup.step', { n: index + 1, total: steps.length })}</span>
              <h2>{t(TITLE[step])}</h2>
              <p>{t(TEXT[step])}</p>
            </div>
          </header>

          {#if step === 'language'}
            <div class="langs" role="radiogroup" aria-label={t('settings.language')}>
              {#each langOptions as [code, label] (code)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={settings.value.language === code}
                  class="lang"
                  class:wide={code === 'system'}
                  onclick={() => set('language', code)}
                >
                  <span class="truncate">{label}</span>
                  {#if settings.value.language === code}<span class="tick"><Icon name="check" size={12} stroke={2.4} /></span>{/if}
                </button>
              {/each}
            </div>
          {:else if step === 'look'}
            <div class="look">
              <div class="themes" role="radiogroup" aria-label={t('settings.theme')}>
                {#each [{ v: 'system', l: t('settings.themeSystem') }, { v: 'light', l: t('settings.themeLight') }, { v: 'dark', l: t('settings.themeDark') }] as o (o.v)}
                  <button type="button" role="radio" aria-checked={settings.value.theme === o.v} class="theme" onclick={() => set('theme', o.v as S['theme'])}>
                    <span class="thumb {o.v}" aria-hidden="true"><span class="win"><i></i><i></i><i></i></span></span>
                    <span>{o.l}</span>
                  </button>
                {/each}
              </div>
              <div class="accents" role="radiogroup" aria-label={t('settings.accent')}>
                {#each ACCENTS as a (a.id)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={settings.value.accent === a.id}
                    class="swatch"
                    style:--c={a.color}
                    title={t(`settings.accentNames.${a.id}` as MessageKey)}
                    aria-label={t(`settings.accentNames.${a.id}` as MessageKey)}
                    onclick={() => set('accent', a.id)}
                  ></button>
                {/each}
              </div>
              <div class="preview" aria-hidden="true">
                <div class="pv-bar">
                  <span class="pv-title">{t('setup.previewTitle')}</span>
                  <span class="pv-btn"><Icon name="extract" size={12} stroke={1.8} />{t('browser.extract')}</span>
                </div>
                <div class="pv-rows">
                  <div class="pv-row"><FileIcon kind="folder" size={16} /><span>{t('extract.desktop')}</span></div>
                  <div class="pv-row sel"><FileIcon kind="image" size={16} /><span>IMG_4021.jpg</span></div>
                  <div class="pv-row"><FileIcon kind="pdf" size={16} /><span>{t('kind.pdf')}.pdf</span></div>
                </div>
                <div class="pv-foot">{t('setup.previewItems', { count: 3 })}</div>
              </div>
            </div>
          {:else if step === 'integration'}
            <div class="group">
              <div class="row">
                <span class="label">{t('setup.explorerMenu')}<small>{t('setup.explorerMenuHint')}</small></span>
                <Toggle bind:checked={contextMenu} label={t('setup.explorerMenu')} />
              </div>
              <div class="row">
                <span class="label">{t('settings.defaultAppTitle')}<small>{t('setup.defaultAppHint')}</small></span>
                <Toggle bind:checked={defaultApp} label={t('settings.defaultAppTitle')} />
              </div>
            </div>
            <div class="fmt-head">
              <span class="group-title">{t('setup.formatsTitle')}</span>
              <span class="links">
                <button type="button" class="btn plain sm" onclick={() => (assoc = [...ASSOC])}>{t('setup.selectAll')}</button>
                <button type="button" class="btn plain sm" onclick={() => (assoc = [])}>{t('setup.selectNone')}</button>
              </span>
            </div>
            <div class="group assoc">
              {#each ASSOC as f (f)}
                <Checkbox
                  checked={assoc.includes(f)}
                  onchange={(v) => (assoc = v ? ASSOC.filter((x) => x === f || assoc.includes(x)) : assoc.filter((x) => x !== f))}
                >
                  <span class="fmt-cell"><FileIcon kind="archive" size={26} ext={FORMAT_EXT[f].slice(1)} /><span>{FORMAT_LABEL[f]}</span></span>
                </Checkbox>
              {/each}
            </div>
            <p class="group-foot">{t('settings.iconsNote')}</p>
          {:else if step === 'updates'}
            <div class="group">
              <div class="row">
                <span class="label">{t('setup.updatesToggle')}</span>
                <Toggle bind:checked={checkUpdates} label={t('setup.updatesToggle')} />
              </div>
            </div>
            <div class="signed">
              <span class="seal" aria-hidden="true"><Icon name="test" size={18} stroke={1.7} /></span>
              <p>{t('setup.updatesHow')}</p>
            </div>
          {:else}
            <ul class="tips">
              <li><span class="tip-ico" style:--tint="#0a84ff"><Icon name="drop" size={16} /></span>{t('setup.tipDrag')}</li>
              {#if settings.sys.os === 'windows'}
                <li><span class="tip-ico" style:--tint="#30b0c7"><Icon name="windows" size={16} /></span>{t('setup.tipExplorer')}</li>
              {/if}
              <li><span class="tip-ico" style:--tint="#bf5af2"><Icon name="quicklook" size={16} /></span>{t('setup.tipSpace')}</li>
            </ul>
          {/if}
        </div>
      {/key}

      <footer>
        {#if step !== 'done'}
          <button type="button" class="btn plain skip" onclick={() => finish(true)}>{t('setup.skip')}</button>
        {/if}
        <span class="sp"></span>
        {#if index > 0}
          <button type="button" class="btn lg" onclick={() => go(-1)}>{t('setup.back')}</button>
        {/if}
        {#if step === 'done'}
          <button type="button" class="btn lg primary" onclick={() => finish(false)}>{t('setup.finish')}</button>
        {:else}
          <button type="button" class="btn lg primary" onclick={() => go(1)}>{t('setup.next')}</button>
        {/if}
      </footer>
    </section>
  </div>
</div>

<style>
  .setup {
    position: fixed;
    inset: 0;
    z-index: 800;
    display: flex;
    flex-direction: column;
    background:
      radial-gradient(900px 600px at 12% 0%, color-mix(in srgb, #6f5cff 26%, transparent), transparent 70%),
      radial-gradient(800px 600px at 100% 100%, color-mix(in srgb, #b44dff 20%, transparent), transparent 70%),
      color-mix(in srgb, var(--bg-sunken) 88%, transparent);
    -webkit-backdrop-filter: blur(28px) saturate(160%);
    backdrop-filter: blur(28px) saturate(160%);
  }
  .bar {
    display: flex;
    height: var(--toolbar-h);
    padding-right: 10px;
    flex: none;
  }
  .sp {
    flex: 1;
    align-self: stretch;
  }
  .card {
    display: grid;
    grid-template-columns: 290px minmax(0, 1fr);
    width: min(940px, calc(100vw - 48px));
    height: min(600px, calc(100vh - 100px));
    margin: auto;
    margin-top: 0;
    border-radius: 18px;
    overflow: hidden;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 26px;
    padding: 30px 24px;
    background:
      radial-gradient(120% 70% at 0% 0%, rgba(255, 255, 255, 0.18), transparent 60%),
      linear-gradient(160deg, #6f5cff, #4b33d6 55%, #2a1677);
    color: #fff;
  }
  .brand img {
    filter: drop-shadow(0 8px 18px rgba(20, 6, 63, 0.45));
    margin-bottom: 14px;
  }
  .brand h1 {
    font-size: 22px;
    line-height: 1.2;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .brand p {
    margin-top: 8px;
    color: rgba(255, 255, 255, 0.78);
    line-height: 1.45;
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 8px;
    border-radius: 8px;
    color: rgba(255, 255, 255, 0.62);
    min-width: 0;
  }
  .steps li.active {
    background: rgba(255, 255, 255, 0.16);
    color: #fff;
    font-weight: 550;
  }
  .steps li.done {
    color: rgba(255, 255, 255, 0.85);
  }
  .dot {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    font-size: var(--fs-xs);
    font-weight: 700;
    box-shadow: inset 0 0 0 1.5px rgba(255, 255, 255, 0.5);
  }
  .active .dot {
    background: #fff;
    color: #4b33d6;
    box-shadow: none;
  }
  .done .dot {
    background: rgba(255, 255, 255, 0.28);
    box-shadow: none;
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .pane {
    flex: 1;
    overflow-y: auto;
    padding: 30px 32px 12px;
    display: grid;
    align-content: start;
    gap: 16px;
  }
  header {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    margin-bottom: 4px;
  }
  .ico {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 78%, white), var(--tint));
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.35);
  }
  header h2 {
    font-size: var(--fs-xl);
    font-weight: 700;
    margin-top: 1px;
  }
  header p {
    margin-top: 3px;
    color: var(--text-2);
    line-height: 1.4;
  }

  .langs {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .lang {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 40px;
    padding: 0 12px 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    font-size: var(--fs-md);
    text-align: left;
    min-width: 0;
  }
  .lang.wide {
    grid-column: 1 / -1;
  }
  .lang:hover {
    background: var(--control-hover);
  }
  .lang[aria-checked='true'] {
    box-shadow: 0 0 0 2px var(--accent);
    background: color-mix(in srgb, var(--accent) 6%, var(--bg-group));
    font-weight: 550;
  }
  .tick {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    flex: none;
  }

  .look {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: auto auto;
    gap: 18px 28px;
    align-items: start;
  }
  .themes {
    display: flex;
    gap: 14px;
  }
  .theme {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    border: 0;
    padding: 0;
    background: none;
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .theme[aria-checked='true'] {
    color: var(--text);
    font-weight: 550;
  }
  .thumb {
    position: relative;
    display: block;
    width: 84px;
    height: 56px;
    border-radius: 9px;
    overflow: hidden;
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    background: linear-gradient(135deg, #c7d2fe, #fbcfe8);
  }
  .thumb.dark {
    background: linear-gradient(135deg, #312e81, #581c87);
  }
  .thumb.system {
    background: linear-gradient(135deg, #c7d2fe 50%, #312e81 50%);
  }
  .win {
    position: absolute;
    left: 11px;
    top: 11px;
    right: 11px;
    bottom: 0;
    border-radius: 5px 5px 0 0;
    background: #fff;
    display: flex;
    gap: 3px;
    padding: 5px;
  }
  .dark .win {
    background: #2a2a2d;
  }
  .system .win {
    background: linear-gradient(135deg, #fff 50%, #2a2a2d 50%);
  }
  .win i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--fill-3);
  }
  .win i:first-child {
    background: var(--accent);
  }
  .theme[aria-checked='true'] .thumb {
    box-shadow:
      0 0 0 2px var(--bg-window),
      0 0 0 4.5px var(--accent);
  }
  .accents {
    grid-column: 1;
    display: flex;
    gap: 10px;
  }
  .swatch {
    position: relative;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--c);
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.18);
  }
  .swatch[aria-checked='true']::after {
    content: '';
    position: absolute;
    inset: 7px;
    border-radius: 50%;
    background: #fff;
  }
  .swatch:focus-visible {
    box-shadow: 0 0 0 3px var(--focus);
  }
  .preview {
    grid-column: 2;
    grid-row: 1 / span 2;
    border-radius: 12px;
    overflow: hidden;
    background: var(--bg-content);
    box-shadow: var(--shadow-card);
    font-size: var(--fs-sm);
  }
  .pv-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 9px 10px 9px 12px;
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep-strong);
  }
  .pv-title {
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pv-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 550;
    flex: none;
  }
  .pv-rows {
    padding: 6px;
  }
  .pv-row {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    padding: 0 6px;
    border-radius: 6px;
  }
  .pv-row.sel {
    background: var(--accent-sel);
    color: #fff;
  }
  .pv-foot {
    padding: 6px 12px;
    color: var(--text-2);
    background: var(--bg-sunken);
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }

  .fmt-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: -10px;
  }
  .links {
    display: flex;
    gap: 2px;
  }
  .assoc {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px 14px;
    padding: 14px;
  }
  .fmt-cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 550;
    font-size: var(--fs-sm);
  }
  .group-foot {
    margin-top: -8px;
  }

  .signed {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--success) 9%, transparent);
  }
  .seal {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: #fff;
    background: linear-gradient(180deg, #4cd964, #1f9d3f);
  }
  .signed p {
    line-height: 1.45;
  }

  .tips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .tips li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    line-height: 1.4;
  }
  .tip-ico {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 78%, white), var(--tint));
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 32px 20px;
  }
  .skip {
    color: var(--text-2);
  }

  @media (max-width: 760px) {
    .card {
      grid-template-columns: 1fr;
      height: auto;
      max-height: calc(100vh - 60px);
    }
    .side {
      display: none;
    }
    .look {
      grid-template-columns: 1fr;
    }
    .preview {
      grid-column: 1;
      grid-row: auto;
    }
    .assoc {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
