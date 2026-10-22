<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import TitleBar from '../chrome/TitleBar.svelte';
  import { i18n, t, type MessageKey } from '../../i18n/index.svelte';
  import { ui, type ToolId } from '../../stores/ui.svelte';
  import { recents } from '../../stores/recents.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { pickAndOpen, pickSourcesAndCompress, openArchive, offerBatch } from '../../stores/actions';
  import { SvelteSet } from 'svelte/reactivity';
  import { extension, hostBasename, hostDirname } from '../../util/tree';
  import { FORMAT_LABEL, FORMAT_TINT } from '../../util/filetypes';
  import { api } from '../../api';

  const TOOLS: { id: ToolId; icon: GlyphName; title: MessageKey; text: MessageKey; tint: string }[] = [
    { id: 'find', icon: 'findDoc', title: 'tools.find', text: 'home.toolFind', tint: '#0a84ff' },
    { id: 'repair', icon: 'wrench', title: 'tools.repair', text: 'home.toolRepair', tint: '#ff9500' },
    { id: 'convert', icon: 'convert', title: 'tools.convert', text: 'home.toolConvert', tint: '#30b0c7' },
    { id: 'test', icon: 'test', title: 'tools.test', text: 'home.toolTest', tint: '#34c759' },
    { id: 'checksums', icon: 'hash', title: 'tools.checksums', text: 'home.toolChecksums', tint: '#8e8e93' },
    { id: 'split', icon: 'scissors', title: 'tools.splitJoin', text: 'home.toolSplitJoin', tint: '#ff2d55' },
    { id: 'benchmark', icon: 'gauge', title: 'tools.benchmark', text: 'home.toolBenchmark', tint: '#5856d6' },
  ];

  const err = $derived(archive.error);

  // recents multi-select (Ctrl/Cmd or Shift) → batch extraction
  const picked = new SvelteSet<string>();
  let anchor = -1;
  function clickRecent(e: MouseEvent, i: number, path: string) {
    if (e.shiftKey && anchor >= 0) {
      const [lo, hi] = anchor < i ? [anchor, i] : [i, anchor];
      picked.clear();
      recents.list.slice(lo, hi + 1).forEach((r) => picked.add(r.path));
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      if (picked.has(path)) picked.delete(path);
      else picked.add(path);
      anchor = i;
      return;
    }
    picked.clear();
    void openArchive(path);
  }
  const shortDir = (p: string) => {
    const d = hostDirname(p);
    const parts = d.split(/[\\/]/).filter(Boolean);
    return parts.length > 2 ? `…${d.includes('\\') ? '\\' : '/'}${parts.slice(-2).join(d.includes('\\') ? '\\' : '/')}` : d;
  };
</script>

<div class="home">
  <TitleBar bordered={false}>
    <div class="spacer" data-tauri-drag-region></div>
    <button type="button" class="tb" title={t('sidebar.settings')} aria-label={t('sidebar.settings')} onclick={() => ui.showSettings()}>
      <Icon name="gear" size={17} />
    </button>
  </TitleBar>

  <div class="scroll">
    <div class="inner">
      {#if err}
        <div class="banner" role="alert">
          <span class="bi"><Icon name="warning" size={18} /></span>
          <div class="bt">
            <strong>{t('errors.openFailed', { name: hostBasename(err.path) })}</strong>
            <span>{err.error.message}</span>
          </div>
          {#if err.error.kind === 'corrupt' && /\.zip$/i.test(err.path)}
            <button
              type="button"
              class="btn"
              onclick={() => {
                const p = err.path;
                archive.error = null;
                ui.showTool('repair');
                window.dispatchEvent(new CustomEvent('astra:repair-path', { detail: p }));
              }}>{t('errors.repairOffer')}</button
            >
          {:else if err.error.kind === 'passwordRequired' || err.error.kind === 'wrongPassword'}
            <button type="button" class="btn" onclick={() => openArchive(err.path)}>{t('errors.enterPassword')}</button>
          {/if}
          <button type="button" class="tb close" aria-label={t('errors.dismiss')} onclick={() => (archive.error = null)}>
            <Icon name="close" size={14} />
          </button>
        </div>
      {/if}

      <section class="hero" class:dragging={ui.dragging} aria-label={t('home.dropTitle')}>
        <div class="drop">
          <div class="drop-art" aria-hidden="true">
            <span class="ring"></span>
            <span class="glyph"><Icon name="drop" size={30} stroke={1.6} /></span>
          </div>
          <h1>{ui.dragging ? t('home.dropActive') : t('home.dropTitle')}</h1>
          <p>{t('home.dropHint')}</p>
        </div>

        <div class="actions">
          <button type="button" class="action" onclick={pickSourcesAndCompress}>
            <span class="a-ico compress"><Icon name="compress" size={22} stroke={1.7} /></span>
            <span class="a-text">
              <strong>{t('home.compressTitle')}</strong>
              <span>{t('home.compressText')}</span>
            </span>
            <span class="kbd">Ctrl+N</span>
          </button>
          <button type="button" class="action" onclick={pickAndOpen}>
            <span class="a-ico open"><Icon name="archive" size={22} stroke={1.7} /></span>
            <span class="a-text">
              <strong>{t('home.openTitle')}</strong>
              <span>{t('home.openText')}</span>
            </span>
            <span class="kbd">Ctrl+O</span>
          </button>
        </div>
      </section>

      <section class="recents" aria-labelledby="recents-h">
        <div class="sec-head">
          <h2 id="recents-h">{t('home.recents')}</h2>
          {#if picked.size > 1}
            <span class="picked">
              <span>{t('home.selectedRecents', { count: picked.size })}</span>
              <button type="button" class="btn sm" onclick={() => picked.clear()}>{t('common.cancel')}</button>
              <button type="button" class="btn sm primary" onclick={() => offerBatch([...picked])}>
                <Icon name="extract" size={13} stroke={1.8} />{t('home.extractSelected')}
              </button>
            </span>
          {:else if recents.list.length}
            <button type="button" class="btn plain sm" onclick={() => recents.clear()}>{t('home.clearRecents')}</button>
          {/if}
        </div>
        {#if !recents.loaded}
          <div class="table">
            {#each [0, 1, 2] as i (i)}
              <div class="r skeleton"><span class="sk ico"></span><span class="sk" style:width="{38 - i * 6}%"></span><span class="sk" style:width="18%"></span></div>
            {/each}
          </div>
        {:else if recents.list.length}
          <div class="table" role="table" aria-labelledby="recents-h">
            <div class="r head" role="row">
              <span role="columnheader" class="c-name">{t('home.colName')}</span>
              <span role="columnheader" class="c-folder">{t('home.colFolder')}</span>
              <span role="columnheader" class="c-size">{t('home.colSize')}</span>
              <span role="columnheader" class="c-date">{t('home.colDate')}</span>
            </div>
            {#each recents.list as r, i (r.path)}
              <button type="button" class="r" class:picked-row={picked.has(r.path)} role="row" aria-selected={picked.has(r.path)} onclick={(e) => clickRecent(e, i, r.path)} title={r.path}>
                <span role="cell" class="c-name">
                  <FileIcon kind="archive" size={20} ext={extension(r.path)} />
                  <span class="truncate">{hostBasename(r.path)}</span>
                  <span class="fmt" style:--tint={FORMAT_TINT[r.format]}>{FORMAT_LABEL[r.format]}</span>
                </span>
                <span role="cell" class="c-folder truncate">{shortDir(r.path)}</span>
                <span role="cell" class="c-size tnum">{i18n.size(r.size)}</span>
                <span role="cell" class="c-date">{i18n.date(r.openedAt)}</span>
              </button>
            {/each}
          </div>
        {:else}
          <div class="empty">
            <Icon name="clock" size={22} />
            <div>
              <strong>{t('home.noRecentsTitle')}</strong>
              <span>{t('home.noRecentsText')}</span>
            </div>
          </div>
        {/if}
      </section>

      <section class="tools" aria-labelledby="tools-h">
        <div class="sec-head"><h2 id="tools-h">{t('home.tools')}</h2></div>
        <div class="tool-grid">
          {#each TOOLS as tool (tool.id)}
            <button type="button" class="tool" onclick={() => ui.showTool(tool.id)}>
              <span class="t-ico" style:--tint={tool.tint}><Icon name={tool.icon} size={17} stroke={1.7} /></span>
              <strong>{t(tool.title)}</strong>
              <span>{t(tool.text)}</span>
            </button>
          {/each}
        </div>
      </section>

      {#if api.isMock}
        <p class="mock-note">Demo · <a href="#demo=browser">browser</a> · <a href="#demo=compress">compress</a> · <a href="#demo=settings">settings</a></p>
      {/if}
    </div>
  </div>
</div>

<style>
  .home {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    background: var(--bg-content);
  }
  .spacer {
    flex: 1;
    align-self: stretch;
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .inner {
    max-width: 860px;
    margin: 0 auto;
    padding: 0 32px 40px;
  }

  /* error banner */
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
    padding: 10px 10px 10px 14px;
    border-radius: var(--r-md);
    background: color-mix(in srgb, var(--danger) 9%, var(--bg-content));
    box-shadow: inset 0 0 0 var(--hair) color-mix(in srgb, var(--danger) 35%, transparent);
  }
  .bi {
    color: var(--danger);
  }
  .bt {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 1px;
  }
  .bt span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .banner .close {
    min-width: 24px;
    height: 24px;
  }

  /* hero */
  .hero {
    display: grid;
    grid-template-columns: 1fr;
    gap: 12px;
  }
  .drop {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 218px;
    padding: 28px;
    border-radius: 16px;
    text-align: center;
    background:
      radial-gradient(120% 140% at 50% 0%, var(--accent-tint) 0%, transparent 60%),
      var(--bg-sunken);
    transition:
      background var(--dur-2),
      transform var(--dur-2) var(--ease);
  }
  .drop::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    border: 1.5px dashed var(--sep-strong);
    pointer-events: none;
    transition: border-color var(--dur-2);
  }
  .dragging .drop {
    background:
      radial-gradient(120% 140% at 50% 0%, var(--accent-tint-2) 0%, transparent 70%),
      var(--accent-tint);
    transform: scale(1.008);
  }
  .dragging .drop::after {
    border-color: var(--accent);
    border-style: solid;
  }
  .drop-art {
    position: relative;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    margin-bottom: 8px;
  }
  .ring {
    position: absolute;
    inset: 0;
    border-radius: 20px;
    background: var(--bg-content);
    box-shadow: var(--shadow-card);
  }
  .glyph {
    position: relative;
    color: var(--accent);
    transition: transform var(--dur-3) var(--ease);
  }
  .dragging .glyph {
    transform: translateY(4px);
  }
  .drop h1 {
    font-size: var(--fs-xl);
    font-weight: 650;
  }
  .drop p {
    color: var(--text-2);
    font-size: var(--fs);
  }

  .actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .action {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 16px;
    border: 0;
    border-radius: var(--r-lg);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-card);
    text-align: left;
    transition:
      box-shadow var(--dur-2),
      transform var(--dur-2) var(--ease);
  }
  .action:hover {
    transform: translateY(-1px);
    box-shadow:
      var(--shadow-card),
      0 8px 24px rgba(0, 0, 0, 0.06);
  }
  .action:active {
    transform: translateY(0);
  }
  .action:focus-visible {
    box-shadow:
      var(--shadow-card),
      0 0 0 3px var(--focus);
  }
  .a-ico {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    color: #fff;
    flex: none;
    box-shadow:
      inset 0 0.5px 0 rgba(255, 255, 255, 0.35),
      0 1px 2px rgba(0, 0, 0, 0.15);
  }
  .a-ico.compress {
    background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 80%, white), var(--accent));
  }
  .a-ico.open {
    background: linear-gradient(180deg, #8f7bff, #5b3fe0);
  }
  .a-text {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .a-text strong {
    font-size: var(--fs-lg);
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .a-text span {
    color: var(--text-2);
    font-size: var(--fs-sm);
    line-height: 1.35;
  }
  .action .kbd {
    align-self: flex-start;
  }

  /* sections */
  section + section {
    margin-top: 28px;
  }
  .sec-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 0 2px 8px;
  }
  .sec-head h2 {
    font-size: var(--fs-lg);
    font-weight: 650;
  }

  .table {
    border-radius: var(--r-md);
    background: var(--bg-elevated);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    overflow: hidden;
  }
  .r {
    display: grid;
    grid-template-columns: minmax(0, 2.2fr) minmax(0, 1.6fr) 84px 150px;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 36px;
    padding: 0 14px;
    border: 0;
    background: transparent;
    text-align: left;
    font-size: var(--fs);
  }
  button.r:nth-child(odd) {
    background: var(--zebra);
  }
  button.r:hover {
    background: var(--accent-tint);
  }
  button.r:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus);
  }
  .r.head {
    height: 28px;
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 500;
    box-shadow: inset 0 calc(-1 * var(--hair)) 0 var(--sep);
  }
  .c-name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .c-folder,
  .c-date {
    color: var(--text-2);
  }
  .c-size {
    text-align: right;
    color: var(--text-2);
  }
  .fmt {
    flex: none;
    padding: 0 5px;
    height: 16px;
    line-height: 16px;
    border-radius: 4px;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--tint);
    background: color-mix(in srgb, var(--tint) 13%, transparent);
  }
  .skeleton {
    grid-template-columns: 22px 1fr 120px;
  }
  .sk {
    display: block;
    height: 10px;
    border-radius: 5px;
    background: var(--fill-2);
    animation: pulse 1.2s ease-in-out infinite alternate;
  }
  .sk.ico {
    width: 20px;
    height: 20px;
    border-radius: 5px;
  }
  @keyframes pulse {
    to {
      opacity: 0.45;
    }
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 18px;
    border-radius: var(--r-md);
    background: var(--bg-sunken);
    color: var(--text-3);
  }
  .empty div {
    display: grid;
    gap: 1px;
  }
  .empty strong {
    color: var(--text);
    font-weight: 550;
  }
  .empty span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }

  .tool-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .tool-grid .tool:first-child {
    grid-column: 1 / -1;
  }
  .picked {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  button.r.picked-row,
  button.r.picked-row:nth-child(odd) {
    background: var(--accent-tint-2);
  }
  .tool {
    display: grid;
    grid-template-columns: auto 1fr;
    grid-template-rows: auto auto;
    column-gap: 10px;
    row-gap: 1px;
    align-items: center;
    padding: 11px 12px;
    border: 0;
    border-radius: var(--r-md);
    background: var(--bg-elevated);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    text-align: left;
    transition: background var(--dur-1);
  }
  .tool:hover {
    background: var(--bg-sunken);
  }
  .tool:focus-visible {
    box-shadow: 0 0 0 3px var(--focus);
  }
  .t-ico {
    grid-row: span 2;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 82%, white), var(--tint));
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.3);
  }
  .tool strong {
    font-weight: 550;
  }
  .tool span:last-child {
    color: var(--text-2);
    font-size: var(--fs-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mock-note {
    margin-top: 24px;
    text-align: center;
    font-size: var(--fs-xs);
    color: var(--text-3);
  }
  .mock-note a {
    color: inherit;
  }

  @media (max-width: 760px) {
    .inner {
      padding: 0 16px 32px;
    }
    .actions,
    .tool-grid {
      grid-template-columns: 1fr;
    }
    .r {
      grid-template-columns: minmax(0, 1fr) 80px;
    }
    .c-folder,
    .c-date {
      display: none;
    }
  }
</style>
