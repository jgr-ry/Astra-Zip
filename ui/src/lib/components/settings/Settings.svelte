<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Select from '../controls/Select.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import { ui, type SettingsPane } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { t, type MessageKey } from '../../i18n/index.svelte';
  import type { Accent, Format, Level, Overwrite, Settings as S } from '../../api';
  import { FORMAT_LABEL, FORMAT_EXT } from '../../util/filetypes';
  import { passwords } from '../../stores/passwords.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import UpdatesPane from './UpdatesPane.svelte';
  import { updates } from '../../stores/updates.svelte';
  import { i18n, NATIVE_NAMES } from '../../i18n/index.svelte';

  interface PaneDef {
    id: SettingsPane;
    icon: GlyphName;
    tint: string;
    key: MessageKey;
  }

  const panes = $derived<PaneDef[]>(
    [
      { id: 'general' as const, icon: 'gear' as const, tint: '#8e8e93', key: 'settings.general' as const },
      { id: 'compression' as const, icon: 'compress' as const, tint: '#5856d6', key: 'settings.compression' as const },
      { id: 'extraction' as const, icon: 'extract' as const, tint: '#007aff', key: 'settings.extraction' as const },
      ...(passwords.supported ? [{ id: 'passwords' as const, icon: 'key' as const, tint: '#34c759', key: 'settings.passwords' as const }] : []),
      ...(settings.shell.supported ? [{ id: 'integration' as const, icon: 'windows' as const, tint: '#30b0c7', key: 'settings.integration' as const }] : []),
      { id: 'updates' as const, icon: 'arrowDownCircle' as const, tint: '#ff2d55', key: 'settings.updatesPane' as const },
      { id: 'advanced' as const, icon: 'cpu' as const, tint: '#ff9500', key: 'settings.advanced' as const },
      { id: 'about' as const, icon: 'star' as const, tint: '#6f5cff', key: 'settings.about' as const },
    ],
  );

  const s = $derived(settings.value);
  const set = <K extends keyof S>(k: K, v: S[K]) => {
    void settings.update({ [k]: v } as Partial<S>);
    if (k === 'showHidden') archive.rebuild(v as boolean);
  };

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

  const FORMATS: Format[] = ['zip', 'sevenZ', 'tarXz', 'tarZst', 'tarGz'];
  const LEVELS: Level[] = ['store', 'fastest', 'fast', 'normal', 'maximum', 'ultra'];
  const ASSOC: Format[] = ['zip', 'sevenZ', 'rar', 'tar', 'tarGz', 'tarXz', 'tarBz2', 'tarZst', 'gz', 'xz', 'bz2', 'zst', 'iso', 'cab', 'arj', 'lzh', 'z', 'lz', 'uue'];
  /** What "Make default" covers (disc images stay with Windows, which mounts them). */
  const DEFAULT_SET: Format[] = ASSOC.filter((f) => f !== 'iso');
  const isDefaultApp = $derived(DEFAULT_SET.every((f) => settings.shell.defaults.includes(f)));
  let makingDefault = $state(false);
  let confirmInWindows = $state(false);

  async function makeDefault() {
    makingDefault = true;
    confirmInWindows = await settings.makeDefault();
    makingDefault = false;
  }

  // Back from Windows' Settings: see what it now opens with Astra Zip.
  $effect(() => {
    if (!confirmInWindows) return;
    const again = () => void settings.refreshShell();
    window.addEventListener('focus', again);
    return () => window.removeEventListener('focus', again);
  });
  $effect(() => {
    if (isDefaultApp) confirmInWindows = false;
  });

  const threadOptions = $derived([
    { value: 0, label: t('common.automatic') },
    ...Array.from({ length: settings.sys.threads }, (_, i) => ({ value: i + 1, label: t('settings.threadsN', { count: i + 1 }) })),
  ]);

  function toggleAssoc(f: Format, on: boolean) {
    const cur = new Set(settings.shell.associations);
    if (on) cur.add(f);
    else cur.delete(f);
    void settings.updateShell(settings.shell.contextMenu, ASSOC.filter((x) => cur.has(x)));
  }

  const LIBS = [
    ['Tauri', 'MIT / Apache-2.0'],
    ['Svelte', 'MIT'],
    ['Inter', 'OFL-1.1'],
    ['zip', 'MIT'],
    ['sevenz-rust2', 'Apache-2.0'],
    ['zstd / zstd-rs', 'BSD / MIT'],
    ['liblzma (xz)', '0BSD'],
    ['flate2 · zlib-rs', 'MIT / Zlib'],
    ['bzip2', 'MIT / Apache-2.0'],
    ['tar', 'MIT / Apache-2.0'],
    ['rayon', 'MIT / Apache-2.0'],
    ['BLAKE3', 'CC0 / Apache-2.0'],
    ['RustCrypto (aes, sha2, hmac, pbkdf2)', 'MIT / Apache-2.0'],
    ['unrar (UnRAR de RARLAB)', 'Licencia UnRAR'],
  ];

  const current = $derived(panes.find((p) => p.id === ui.settingsPane) ?? panes[0]);

  let newPw = $state('');
  let shown = $state<string | null>(null);
  function addPw() {
    const v = newPw;
    newPw = '';
    void passwords.add(v);
  }
  const mask = (p: string) => '•'.repeat(Math.min(14, Math.max(8, p.length)));
</script>

<div class="settings">
  <aside class="nav" aria-label={t('settings.title')}>
    <TitleBar controls={false} bordered={false} leading>
      <button type="button" class="tb" onclick={() => ui.leaveSettings()} aria-label={t('common.back')} title={t('common.back')}>
        <Icon name="back" size={18} stroke={1.8} />
      </button>
      <span class="nav-title" data-tauri-drag-region>{t('settings.title')}</span>
    </TitleBar>
    <ul role="tablist" aria-orientation="vertical">
      {#each panes as p (p.id)}
        <li>
          <button
            type="button"
            role="tab"
            aria-selected={current.id === p.id}
            class="pane-btn"
            class:active={current.id === p.id}
            onclick={() => (ui.settingsPane = p.id)}
          >
            <span class="sq" style:--tint={p.tint}><Icon name={p.icon} size={13} stroke={1.9} /></span>
            <span class="truncate">{t(p.key)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </aside>

  <div class="content" role="tabpanel" aria-label={t(current.key)}>
    <TitleBar>
      <h1 class="title" data-tauri-drag-region>{t(current.key)}</h1>
    </TitleBar>
    <div class="scroll">
      <div class="inner">
        {#if current.id === 'general'}
          <div>
            <p class="group-title">{t('settings.appearance')}</p>
            <div class="group">
              <div class="row tall">
                <span class="label">{t('settings.theme')}</span>
                <div class="themes" role="radiogroup" aria-label={t('settings.theme')}>
                  {#each [{ v: 'system', l: t('settings.themeSystem') }, { v: 'light', l: t('settings.themeLight') }, { v: 'dark', l: t('settings.themeDark') }] as o (o.v)}
                    <button type="button" role="radio" aria-checked={s.theme === o.v} class="theme" onclick={() => set('theme', o.v as S['theme'])}>
                      <span class="thumb {o.v}" aria-hidden="true">
                        <span class="win"><i></i><i></i><i></i></span>
                      </span>
                      <span>{o.l}</span>
                    </button>
                  {/each}
                </div>
              </div>
              <div class="row">
                <span class="label">{t('settings.accent')}</span>
                <div class="accents" role="radiogroup" aria-label={t('settings.accent')}>
                  {#each ACCENTS as a (a.id)}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={s.accent === a.id}
                      class="swatch"
                      style:--c={a.color}
                      title={t(`settings.accentNames.${a.id}` as MessageKey)}
                      aria-label={t(`settings.accentNames.${a.id}` as MessageKey)}
                      onclick={() => set('accent', a.id)}
                    ></button>
                  {/each}
                </div>
              </div>
              <div class="row">
                <span class="label">{t('settings.language')}<small>{t('settings.languageHint')}</small></span>
                <Select
                  label={t('settings.language')}
                  value={s.language}
                  minWidth={210}
                  onchange={(v) => set('language', v)}
                  options={[
                    { value: 'system' as const, label: t('settings.languageAuto', { name: NATIVE_NAMES[i18n.system] }) },
                    ...settings.languages.available.map(([code, name]) => ({ value: code as typeof s.language, label: name })),
                  ]}
                />
              </div>
            </div>
          </div>
          <div class="group">
            <div class="row">
              <span class="label">{t('settings.showHidden')}<small>{t('settings.showHiddenHint')}</small></span>
              <Toggle checked={s.showHidden} label={t('settings.showHidden')} onchange={(v) => set('showHidden', v)} />
            </div>
            <div class="row">
              <span class="label">{t('settings.confirmDelete')}</span>
              <Toggle checked={s.confirmDelete} label={t('settings.confirmDelete')} onchange={(v) => set('confirmDelete', v)} />
            </div>
          </div>
          <div class="rerun">
            <button type="button" class="btn" onclick={() => (ui.setup = true)}>
              <Icon name="star" size={13} stroke={1.6} />{t('setup.rerun')}
            </button>
          </div>
        {:else if current.id === 'compression'}
          <div class="group">
            <div class="row">
              <span class="label">{t('settings.defaultFormat')}</span>
              <Select
                label={t('settings.defaultFormat')}
                value={s.defaultFormat}
                minWidth={130}
                onchange={(v) => set('defaultFormat', v)}
                options={FORMATS.map((f) => ({ value: f, label: FORMAT_LABEL[f] }))}
              />
            </div>
            <div class="row">
              <span class="label">{t('settings.defaultLevel')}<small>{t(`compress.levelHint.${s.defaultLevel}` as MessageKey)}</small></span>
              <Select
                label={t('settings.defaultLevel')}
                value={s.defaultLevel}
                minWidth={150}
                onchange={(v) => set('defaultLevel', v)}
                options={LEVELS.map((l) => ({ value: l, label: t(`compress.levels.${l}` as MessageKey) }))}
              />
            </div>
            <div class="row">
              <span class="label">{t('settings.defaultMethod')}<small>{s.defaultZipMethod === 'zstd' ? t('compress.methods.zstdHint') : t('compress.methods.deflateHint')}</small></span>
              <Segmented
                label={t('settings.defaultMethod')}
                size="sm"
                value={s.defaultZipMethod === 'zstd' ? 'zstd' : 'deflate'}
                onchange={(v) => set('defaultZipMethod', v)}
                options={[
                  { value: 'deflate', label: 'Deflate' },
                  { value: 'zstd', label: 'Zstandard' },
                ]}
              />
            </div>
          </div>
          <div class="group">
            <div class="row">
              <span class="label">{t('settings.smartStore')}<small>{t('settings.smartStoreHint')}</small></span>
              <Toggle checked={s.smartStore} label={t('settings.smartStore')} onchange={(v) => set('smartStore', v)} />
            </div>
          </div>
        {:else if current.id === 'extraction'}
          <div>
            <p class="group-title">{t('settings.overwrite')}</p>
            <div class="group">
              <div class="row">
                <Segmented
                  label={t('settings.overwrite')}
                  stretch
                  value={s.overwrite}
                  onchange={(v: Overwrite) => set('overwrite', v)}
                  options={[
                    { value: 'ask', label: t('overwrite.ask') },
                    { value: 'replace', label: t('overwrite.replace') },
                    { value: 'skip', label: t('overwrite.skip') },
                    { value: 'rename', label: t('overwrite.rename') },
                    { value: 'newer', label: t('overwrite.newer') },
                  ]}
                />
              </div>
            </div>
          </div>
          <div class="group">
            <div class="row">
              <span class="label">{t('settings.afterExtract')}</span>
              <Toggle checked={s.afterExtract === 'openFolder'} label={t('settings.afterExtract')} onchange={(v) => set('afterExtract', v ? 'openFolder' : 'nothing')} />
            </div>
          </div>
        {:else if current.id === 'passwords'}
          <div>
            <div class="group">
              <div class="row pw-intro">
                <span class="key-ico"><Icon name="key" size={18} stroke={1.7} /></span>
                <span class="label">{t('settings.passwordsSaved', { count: passwords.list.length })}<small>{t('settings.passwordsHint')}</small></span>
              </div>
            </div>
          </div>
          <div>
            <div class="group">
              {#each passwords.list as pw (pw)}
                <div
                  class="row pw-row"
                  role="listitem"
                  onpointerenter={() => (shown = pw)}
                  onpointerleave={() => shown === pw && (shown = null)}
                >
                  <span class="label mono pw-text" class:masked={shown !== pw}>{shown === pw ? pw : mask(pw)}</span>
                  <button type="button" class="tb" aria-pressed={shown === pw} title={shown === pw ? t('settings.passwordsHide') : t('settings.passwordsReveal')} aria-label={shown === pw ? t('settings.passwordsHide') : t('settings.passwordsReveal')} onclick={() => (shown = shown === pw ? null : pw)}>
                    <Icon name={shown === pw ? 'eyeOff' : 'eye'} size={15} />
                  </button>
                  <button type="button" class="tb del" title={t('common.remove')} aria-label={t('common.remove')} onclick={() => passwords.remove(pw)}>
                    <Icon name="trash" size={15} />
                  </button>
                </div>
              {:else}
                <div class="row"><span class="label muted">{t('settings.passwordsEmpty')}</span></div>
              {/each}
              <form
                class="row add-row"
                onsubmit={(e) => {
                  e.preventDefault();
                  addPw();
                }}
              >
                <input class="field grow" type="password" bind:value={newPw} placeholder={t('settings.passwordsPlaceholder')} aria-label={t('settings.passwordsPlaceholder')} autocomplete="off" />
                <button type="submit" class="btn" disabled={!newPw}><Icon name="plus" size={12} stroke={2} />{t('settings.passwordsAdd')}</button>
              </form>
            </div>
          </div>
        {:else if current.id === 'integration'}
          <div>
            <div class="group default-app" class:ok={isDefaultApp}>
              <span class="da-icon" aria-hidden="true"><Icon name={isDefaultApp ? 'checkCircle' : 'star'} size={20} stroke={1.7} /></span>
              <span class="label">
                {isDefaultApp ? t('settings.defaultAppOn') : t('settings.defaultAppTitle')}
                <small>{isDefaultApp ? t('settings.defaultAppOnHint') : t('settings.defaultAppHint')}</small>
              </span>
              {#if !isDefaultApp}
                <button type="button" class="btn primary" disabled={makingDefault} onclick={makeDefault}>{t('settings.defaultAppButton')}</button>
              {/if}
            </div>
            {#if confirmInWindows && !isDefaultApp}
              <p class="group-foot confirm" role="status"><Icon name="info" size={13} stroke={1.8} />{t('settings.defaultAppConfirm')}</p>
            {/if}
          </div>
          <div>
            <div class="group">
              <div class="row">
                <span class="label">{t('settings.contextMenu')}<small>{t('settings.contextMenuHint')}</small></span>
                <Toggle checked={settings.shell.contextMenu} label={t('settings.contextMenu')} onchange={(v) => settings.updateShell(v, settings.shell.associations)} />
              </div>
            </div>
          </div>
          <div>
            <p class="group-title">{t('settings.associations')}</p>
            <div class="group">
              <div class="assoc">
                {#each ASSOC as f (f)}
                  <Checkbox checked={settings.shell.associations.includes(f)} onchange={(v) => toggleAssoc(f, v)}>
                    <span class="fmt-cell">
                      <FileIcon kind="archive" size={30} ext={FORMAT_EXT[f].slice(1)} />
                      <span class="fmt">{FORMAT_LABEL[f]}</span>
                      {#if settings.shell.associations.includes(f) && !settings.shell.defaults.includes(f)}
                        <span class="other-app" title={t('settings.otherAppHint')}><Icon name="warning" size={11} stroke={1.8} /></span>
                      {/if}
                    </span>
                  </Checkbox>
                {/each}
              </div>
            </div>
            <p class="group-foot">{t('settings.associationsHint')} {t('settings.iconsNote')}</p>
          </div>
        {:else if current.id === 'updates'}
          <UpdatesPane />
        {:else if current.id === 'advanced'}
          <div>
            <div class="group">
              <div class="row">
                <span class="label">{t('settings.threads')}<small>{t('settings.threadsHint', { count: settings.sys.threads })}</small></span>
                <Select label={t('settings.threads')} value={s.threads} minWidth={140} onchange={(v) => set('threads', v)} options={threadOptions} />
              </div>
            </div>
          </div>
        {:else}
          <div class="about">
            <img src="/icon.svg" alt="" width="104" height="104" />
            <h2>Astra Zip</h2>
            <p class="ver">{t('settings.version', { version: settings.sys.version })}</p>
            <p class="by">{t('settings.by')}</p>
            {#if updates.info?.configured && updates.info?.supported}
              <button
                type="button"
                class="btn about-check"
                onclick={() => {
                  ui.settingsPane = 'updates';
                  void updates.check();
                }}><Icon name="arrowDownCircle" size={14} />{t('updates.shortcut')}</button
              >
            {/if}
          </div>
          <div>
            <p class="group-title">{t('settings.licenses')}</p>
            <div class="group">
              {#each LIBS as [name, lic] (name)}
                <div class="row lib"><span class="label">{name}</span><span class="lic">{lic}</span></div>
              {/each}
            </div>
            <p class="group-foot">{t('settings.unrarNote')}</p>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .settings {
    display: flex;
    height: 100%;
    min-width: 0;
  }
  .nav {
    width: 220px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--bg-sidebar);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: inset calc(-1 * var(--hair)) 0 0 var(--sep-strong);
  }
  :global([data-wallpaper='true']) .nav {
    background: color-mix(in srgb, var(--bg-sidebar) 55%, transparent);
  }
  .nav-title {
    font-weight: 650;
    font-size: var(--fs-md);
    flex: 1;
    align-self: stretch;
    display: flex;
    align-items: center;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 4px 10px;
    display: grid;
    gap: 1px;
  }
  .pane-btn {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    font-size: var(--fs);
    text-align: left;
  }
  .pane-btn:hover {
    background: var(--fill);
  }
  .pane-btn.active {
    background: var(--accent);
    color: var(--on-accent);
  }
  .sq {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 5.5px;
    color: #fff;
    flex: none;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 80%, white), var(--tint));
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.3);
  }
  .content {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg-grouped);
  }
  .title {
    flex: 1;
    align-self: stretch;
    display: flex;
    align-items: center;
    font-size: var(--fs-lg);
    font-weight: 700;
    padding-left: 8px;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  .inner {
    max-width: 620px;
    margin: 0 auto;
    padding: 22px 28px 40px;
    display: grid;
    gap: 22px;
  }
  .row.tall {
    align-items: flex-start;
    padding-top: 12px;
    padding-bottom: 12px;
  }
  .themes {
    display: flex;
    gap: 14px;
  }
  .theme {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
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
    width: 72px;
    height: 48px;
    border-radius: 8px;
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
    left: 10px;
    top: 10px;
    right: 10px;
    bottom: 0;
    border-radius: 5px 5px 0 0;
    background: #fff;
    display: flex;
    gap: 3px;
    padding: 4px;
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
      0 0 0 2px var(--bg-group),
      0 0 0 4.5px var(--accent);
  }
  .accents {
    display: flex;
    gap: 9px;
  }
  .swatch {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--c);
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.18);
    position: relative;
  }
  .swatch[aria-checked='true']::after {
    content: '';
    position: absolute;
    inset: 6px;
    border-radius: 50%;
    background: #fff;
  }
  .swatch:focus-visible {
    box-shadow: 0 0 0 3px var(--focus);
  }
  .default-app {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px;
  }
  .default-app .label {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }
  .default-app .label small {
    display: block;
    margin-top: 2px;
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 400;
    line-height: 1.35;
  }
  .da-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    color: #fff;
    background: linear-gradient(180deg, #ffcf5c, #f59e0b);
  }
  .default-app.ok .da-icon {
    background: linear-gradient(180deg, #5fe07c, #28a745);
  }
  .confirm {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    color: var(--text);
  }
  .other-app {
    display: inline-grid;
    color: #d97706;
  }
  .assoc {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px 16px;
    padding: 14px;
  }
  .fmt-cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .pw-intro {
    padding-top: 12px;
    padding-bottom: 12px;
  }
  .key-ico {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(180deg, #5fe07c, #28a745);
    flex: none;
  }
  .pw-row {
    min-height: 36px;
  }
  .pw-text {
    letter-spacing: 0.04em;
    user-select: text;
  }
  .pw-text.masked {
    color: var(--text-2);
    letter-spacing: 0.12em;
  }
  .pw-row .tb {
    min-width: 26px;
    height: 24px;
  }
  .pw-row .tb.del:hover {
    color: var(--danger);
  }
  .add-row {
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .muted {
    color: var(--text-2);
  }
  .fmt {
    font-weight: 550;
    font-size: var(--fs-sm);
  }
  .rerun {
    display: flex;
    justify-content: flex-end;
  }
  .about-check {
    margin-top: 14px;
  }
  .about {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    padding-top: 10px;
  }
  .about img {
    filter: drop-shadow(0 8px 18px rgba(60, 30, 180, 0.3));
    margin-bottom: 12px;
  }
  .about h2 {
    font-size: 24px;
    font-weight: 700;
  }
  .ver {
    color: var(--text-2);
    margin-top: 2px;
  }
  .by {
    margin-top: 8px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .row.lib {
    min-height: 32px;
  }
  .lic {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
</style>
