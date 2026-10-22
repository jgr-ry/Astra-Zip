<script lang="ts">
  import { onMount } from 'svelte';
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Donut from '../controls/Donut.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { FORMAT_LABEL, FORMAT_TINT, kindOfName } from '../../util/filetypes';
  import { hostBasename, hostDirname, extension } from '../../util/tree';
  import { savings, formatCrc } from '../../util/format';
  import { scanCurrent, setComment } from '../../stores/actions';
  import { canScan } from './browserActions';
  import { kindLabel } from './kindLabel';
  import { api } from '../../api';

  const a = $derived(archive.opened!);
  const info = $derived(a.info);
  const sv = $derived(savings(info.unpacked, info.packed));
  const sel = $derived(archive.selectedNodes.length === 1 ? archive.selectedNodes[0] : null);
  const canComment = $derived(a.canEdit && info.format === 'zip');

  let editing = $state(false);
  let draft = $state('');
  let ta = $state<HTMLTextAreaElement>();

  function edit() {
    draft = info.comment ?? '';
    editing = true;
    queueMicrotask(() => ta?.focus());
  }

  async function save() {
    editing = false;
    if ((info.comment ?? '') !== draft) await setComment(draft);
  }

  onMount(() => {
    const h = () => canComment && edit();
    window.addEventListener('astra:edit-comment', h);
    return () => window.removeEventListener('astra:edit-comment', h);
  });

  const encryption = $derived(
    info.encryptedNames ? t('inspector.encryptionNames') : info.encrypted ? t('inspector.encryptionFiles') : t('inspector.encryptionNone'),
  );
</script>

<aside class="inspector" aria-label={t('inspector.title')} transition:fly={{ x: 24, duration: 240, easing: cubicOut }}>
  <div class="head">
    <h2>{t('inspector.title')}</h2>
    <button type="button" class="tb" aria-label={t('inspector.close')} title={t('inspector.close')} onclick={() => (ui.inspector = false)}>
      <Icon name="close" size={14} />
    </button>
  </div>

  <div class="scroll">
    <section class="card hero">
      <div class="badge" style:--tint={FORMAT_TINT[info.format]}>
        <span class="glint" aria-hidden="true"><Icon name="star" size={12} stroke={0} /></span>
        {FORMAT_LABEL[info.format]}
      </div>
      <div class="hero-text">
        <strong class="name" title={info.path}>{hostBasename(info.path)}</strong>
        <span>{i18n.size(info.archiveSize)} · {t('common.files', { count: info.files })}</span>
      </div>
    </section>

    <section class="card donut-card">
      <Donut size={96} thickness={11} value={sv} label={sv === null ? '—' : i18n.percent(sv)} sub={t('inspector.savings')} />
      <dl class="mini">
        <div>
          <dt><span class="dot orig"></span>{t('inspector.unpacked')}</dt>
          <dd class="tnum">{i18n.size(info.unpacked)}</dd>
        </div>
        <div>
          <dt><span class="dot packed"></span>{t('inspector.packed')}</dt>
          <dd class="tnum">{i18n.size(info.packed)}</dd>
        </div>
        {#if sv !== null && sv > 0}
          <div class="saved">{t('inspector.savedBytes', { size: i18n.size(info.unpacked - info.packed) })}</div>
        {/if}
      </dl>
    </section>

    <section class="card">
      <dl class="props">
        <div><dt>{t('inspector.contents')}</dt><dd>{t('common.files', { count: info.files })}, {t('common.folders', { count: info.dirs })}</dd></div>
        <div>
          <dt>{t('inspector.encryption')}</dt>
          <dd class="enc" class:on={info.encrypted}>
            {#if info.encrypted}<Icon name="lockFill" size={12} />{/if}{encryption}
          </dd>
        </div>
        <div><dt>{t('inspector.solid')}</dt><dd>{info.solid ? t('common.yes') : t('common.no')}</dd></div>
        <div><dt>{t('inspector.volumes')}</dt><dd>{info.volumes}</dd></div>
        <div><dt>{t('inspector.methods')}</dt><dd>{info.methods.length ? info.methods.join(', ') : '—'}</dd></div>
        <div>
          <dt>{t('inspector.location')}</dt>
          <dd>
            <button type="button" class="link truncate" title={info.path} onclick={() => api.revealPath(info.path)}>{hostDirname(info.path)}</button>
          </dd>
        </div>
      </dl>
    </section>

    {#if canScan()}
      <button type="button" class="card scan" onclick={scanCurrent}>
        <span class="scan-ico"><Icon name="shield" size={16} /></span>
        <span class="truncate">{t('browser.scan')}</span>
        <Icon name="chevronRight" size={11} stroke={2} />
      </button>
    {/if}

    <section class="card">
      <div class="sec-head">
        <h3>{t('inspector.comment')}</h3>
        {#if canComment && !editing}
          <button type="button" class="btn plain sm" onclick={edit}>{t('inspector.editComment')}</button>
        {/if}
      </div>
      {#if editing}
        <textarea
          class="field"
          rows="4"
          bind:this={ta}
          bind:value={draft}
          placeholder={t('browser.commentPlaceholder')}
          onkeydown={(e) => {
            if (e.key === 'Escape') {
              e.stopPropagation();
              editing = false;
            } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) void save();
          }}
        ></textarea>
        <div class="edit-actions">
          <button type="button" class="btn sm" onclick={() => (editing = false)}>{t('common.cancel')}</button>
          <button type="button" class="btn sm primary" onclick={save}>{t('common.save')}</button>
        </div>
      {:else if info.comment}
        <p class="comment">{info.comment}</p>
      {:else}
        <p class="comment none">{t('inspector.noComment')}</p>
      {/if}
    </section>

    {#if sel}
      <section class="card">
        <div class="sec-head"><h3>{t('inspector.selection')}</h3></div>
        <div class="sel">
          <FileIcon kind={kindOfName(sel.name, sel.isDir)} size={34} ext={extension(sel.name)} locked={sel.encrypted && !sel.isDir} />
          <div class="sel-text">
            <strong class="truncate" title={sel.name}>{sel.name}</strong>
            <span>{kindLabel(sel)}</span>
          </div>
        </div>
        <dl class="props">
          <div><dt>{t('browser.col.size')}</dt><dd class="tnum">{i18n.size(sel.size)}</dd></div>
          <div><dt>{t('browser.col.packed')}</dt><dd class="tnum">{i18n.size(sel.packed)}</dd></div>
          <div><dt>{t('inspector.modified')}</dt><dd>{i18n.dateLong(sel.modified)}</dd></div>
          {#if sel.entry && !sel.isDir}
            <div><dt>{t('inspector.method')}</dt><dd>{sel.entry.method ?? '—'}</dd></div>
            <div><dt>{t('inspector.crc')}</dt><dd class="mono">{formatCrc(sel.entry.crc32)}</dd></div>
          {/if}
          <div><dt>{t('inspector.path')}</dt><dd class="truncate" title={sel.path}>{sel.path}</dd></div>
        </dl>
      </section>
    {/if}
  </div>
</aside>

<style>
  .inspector {
    width: 272px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--bg-sunken);
    box-shadow: inset var(--hair) 0 0 var(--sep-strong);
    min-height: 0;
  }
  :global([data-mica='true']) .inspector {
    background: color-mix(in srgb, var(--bg-sunken) 70%, transparent);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 4px 16px;
  }
  .head h2 {
    font-size: var(--fs-md);
  }
  .head .tb {
    min-width: 24px;
    height: 24px;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 6px 12px 16px;
    display: grid;
    align-content: start;
    gap: 10px;
  }
  .card {
    padding: 12px;
    border-radius: var(--r-md);
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    min-width: 0;
  }
  .scan {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border: 0;
    text-align: left;
    font-size: var(--fs);
    color: var(--text);
  }
  .scan:hover {
    background: var(--control-hover);
  }
  .scan .truncate {
    flex: 1;
  }
  .scan > :global(svg:last-child) {
    color: var(--text-3);
  }
  .scan-ico {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    color: #fff;
    background: linear-gradient(180deg, #4cc3ff, #0a84ff);
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .badge {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    border-radius: 16px;
    color: #fff;
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 750;
    letter-spacing: 0.01em;
    background:
      radial-gradient(100% 90% at 25% 10%, rgba(255, 255, 255, 0.35), transparent 60%),
      linear-gradient(160deg, color-mix(in srgb, var(--tint) 75%, white), var(--tint) 55%, color-mix(in srgb, var(--tint) 70%, black));
    box-shadow:
      inset 0 0.5px 0 rgba(255, 255, 255, 0.4),
      0 4px 12px color-mix(in srgb, var(--tint) 35%, transparent);
  }
  .glint {
    position: absolute;
    top: 8px;
    right: 8px;
    color: #fff;
    opacity: 0.85;
  }
  .glint :global(path) {
    fill: currentColor;
  }
  .hero-text {
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .name {
    font-weight: 600;
    font-size: var(--fs-md);
    letter-spacing: -0.01em;
    word-break: break-word;
    line-height: 1.25;
  }
  .hero-text span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .donut-card {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .mini {
    margin: 0;
    display: grid;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }
  .mini div {
    display: grid;
  }
  .mini dt {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .mini dd {
    margin: 0;
    font-weight: 600;
    padding-left: 12px;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
  .dot.orig {
    background: var(--fill-3);
  }
  .dot.packed {
    background: var(--accent);
  }
  .saved {
    color: var(--success);
    font-size: var(--fs-sm);
    font-weight: 500;
  }
  .props {
    margin: 0;
    display: grid;
    gap: 0;
  }
  .props div {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr);
    gap: 8px;
    padding: 5px 0;
    align-items: baseline;
  }
  .props div + div {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .props dt {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .props dd {
    margin: 0;
    font-size: var(--fs-sm);
    min-width: 0;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .enc {
    display: flex;
    gap: 4px;
    align-items: center;
    justify-content: flex-end;
  }
  .enc.on {
    color: #b98500;
  }
  :global([data-theme='dark']) .enc.on {
    color: #ffc93c;
  }
  .link {
    max-width: 100%;
    border: 0;
    padding: 0;
    background: none;
    color: var(--accent-text);
    font-size: var(--fs-sm);
    direction: rtl;
    text-align: right;
  }
  .link:hover {
    text-decoration: underline;
  }
  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 6px;
    min-height: 22px;
  }
  .sec-head h3 {
    font-size: var(--fs);
    font-weight: 600;
    letter-spacing: -0.005em;
  }
  .comment {
    font-size: var(--fs-sm);
    white-space: pre-wrap;
    line-height: 1.45;
    user-select: text;
  }
  .comment.none {
    color: var(--text-3);
  }
  textarea {
    width: 100%;
    font-size: var(--fs-sm);
  }
  .edit-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 8px;
  }
  .sel {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
  }
  .sel-text {
    display: grid;
    min-width: 0;
  }
  .sel-text span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
</style>
