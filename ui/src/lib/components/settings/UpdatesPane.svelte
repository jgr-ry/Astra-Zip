<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { updates, notesToItems } from '../../stores/updates.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { i18n, t, type MessageKey } from '../../i18n/index.svelte';
  import { intlLocale } from '../../util/format';

  const info = $derived(updates.info);
  const st = $derived(updates.state);
  const version = $derived(info?.current ?? settings.sys.version);

  function fmtDate(iso: string | null): string {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return new Intl.DateTimeFormat(intlLocale(i18n.locale), { dateStyle: 'long' }).format(d);
  }

  const fraction = $derived(st.s === 'downloading' && st.total ? Math.min(1, st.done / st.total) : null);
</script>

<div class="pane">
  <div class="group">
    <div class="row hero">
      <img src="/icon.svg" alt="" width="48" height="48" />
      <span class="label">
        <strong>Astra Zip {version}</strong>
        <small>{t('updates.current')}</small>
      </span>
      {#if info?.configured !== false && info?.supported !== false}
        <button type="button" class="btn" disabled={updates.busy} onclick={() => updates.check()}>
          {#if st.s === 'checking'}<span class="spin" aria-hidden="true"></span>{/if}
          {t('updates.checkNow')}
        </button>
      {/if}
    </div>
  </div>

  {#if info && !info.configured}
    <div class="notice neutral">
      <Icon name="info" size={20} />
      <div>
        <strong>{t('updates.notConfigured')}</strong>
        <p>{t('updates.notConfiguredText')}</p>
      </div>
    </div>
  {:else if info && !info.supported}
    <div class="notice neutral">
      <Icon name="boxArrow" size={20} />
      <div>
        <strong>{t('updates.unsupported')}</strong>
        <p>{t('updates.unsupportedText')}</p>
      </div>
    </div>
  {:else}
    {#if st.s === 'checking'}
      <div class="status" aria-live="polite"><span class="spin big" aria-hidden="true"></span><span>{t('updates.checking')}</span></div>
    {:else if st.s === 'upToDate'}
      <div class="notice ok" aria-live="polite">
        <Icon name="checkCircle" size={22} />
        <div>
          <strong>{t('updates.upToDate')}</strong>
          <p>{t('updates.upToDateText', { version })}</p>
        </div>
      </div>
    {:else if st.s === 'available' || st.s === 'downloading' || st.s === 'installing'}
      {@const m = st.m}
      <div class="release" aria-live="polite">
        <div class="rel-head">
          <span class="rel-ico" aria-hidden="true"><Icon name="star" size={18} stroke={0} /></span>
          <div class="rel-titles">
            <strong>{t('updates.available', { version: m.version })}</strong>
            {#if m.date}<span>{t('updates.releasedOn', { date: fmtDate(m.date) })}</span>{/if}
          </div>
        </div>
        {#if notesToItems(m.notes).length}
          <ul class="notes">
            {#each notesToItems(m.notes) as n, i (i)}
              <li>{n}</li>
            {/each}
          </ul>
        {/if}
        {#if st.s === 'available'}
          <div class="rel-actions">
            <span class="signed"><Icon name="test" size={13} />{t('updates.signed')}</span>
            <button type="button" class="btn lg primary" onclick={() => updates.install()}>
              <Icon name="arrowDownCircle" size={15} />{t('updates.install')}
            </button>
          </div>
        {:else if st.s === 'downloading'}
          <div class="prog">
            <div class="prog-head">
              <span>{t('updates.downloading', { version: m.version })}</span>
              <span class="tnum">
                {#if st.total}{t('updates.downloadingOf', { done: i18n.size(st.done), total: i18n.size(st.total) })}{:else}{i18n.size(st.done)}{/if}
              </span>
            </div>
            <div class="bar" class:indet={fraction === null} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={fraction === null ? undefined : Math.round(fraction * 100)}>
              <span style:transform="scaleX({fraction ?? 0.3})"></span>
            </div>
          </div>
        {:else}
          <div class="prog">
            <div class="prog-head"><span class="installing"><span class="spin" aria-hidden="true"></span>{t('updates.installing')}</span></div>
            <p class="muted">{t('updates.installingText')}</p>
          </div>
        {/if}
      </div>
    {:else if st.s === 'error'}
      <div class="notice bad" role="alert">
        <Icon name="warning" size={22} />
        <div>
          <strong>{t(`updates.errors.${st.code}` as MessageKey)}</strong>
        </div>
        <button type="button" class="btn" onclick={() => (st.during === 'install' ? updates.install() : updates.check())}>{t('updates.retry')}</button>
      </div>
    {/if}

    <div class="group">
      <div class="row">
        <span class="label">{t('updates.auto')}<small>{t('updates.autoHint')}</small></span>
        <Toggle checked={settings.value.checkUpdates} label={t('updates.auto')} onchange={(v) => settings.update({ checkUpdates: v })} />
      </div>
    </div>
  {/if}

  {#if info?.host}
    <p class="host">{t('updates.host', { host: info.host })}</p>
  {/if}
</div>

<style>
  .pane {
    display: grid;
    gap: 16px;
  }
  .hero {
    gap: 14px;
    padding-top: 12px;
    padding-bottom: 12px;
  }
  .hero img {
    filter: drop-shadow(0 3px 6px rgba(60, 30, 180, 0.25));
  }
  .hero strong {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .btn .spin {
    width: 11px;
    height: 11px;
    border-width: 1.6px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 4px;
    color: var(--text-2);
  }
  .spin {
    display: inline-block;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--fill-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
    flex: none;
  }
  .spin.big {
    width: 18px;
    height: 18px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .notice {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px;
    border-radius: 12px;
  }
  .notice > div {
    flex: 1;
    min-width: 0;
  }
  .notice p {
    margin-top: 3px;
    color: var(--text-2);
    line-height: 1.45;
  }
  .notice.ok {
    background: color-mix(in srgb, var(--success) 10%, transparent);
    color: var(--success);
  }
  .notice.ok strong,
  .notice.bad strong,
  .notice.neutral strong {
    color: var(--text);
    font-weight: 600;
  }
  .notice.bad {
    align-items: center;
    background: color-mix(in srgb, var(--danger) 10%, transparent);
    color: var(--danger);
  }
  .notice.bad strong {
    font-weight: 500;
    line-height: 1.4;
  }
  .notice.neutral {
    background: var(--fill);
    color: var(--text-2);
  }

  .release {
    display: grid;
    gap: 12px;
    padding: 16px;
    border-radius: 12px;
    background: var(--bg-group);
    box-shadow: 0 0 0 1.5px color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .rel-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .rel-ico {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    color: #fff;
    background: linear-gradient(160deg, #8a74ff, #4b33d6);
    flex: none;
  }
  .rel-ico :global(path) {
    fill: currentColor;
  }
  .rel-titles {
    display: grid;
    min-width: 0;
  }
  .rel-titles strong {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .rel-titles span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .notes {
    margin: 0;
    padding: 0 0 0 20px;
    display: grid;
    gap: 4px;
    line-height: 1.45;
  }
  .notes li::marker {
    color: var(--accent);
  }
  .rel-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .signed {
    flex: 1;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 180px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .prog {
    display: grid;
    gap: 8px;
  }
  .prog-head {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .installing {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-weight: 550;
  }
  .bar {
    position: relative;
    height: 6px;
    border-radius: 3px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .bar span {
    position: absolute;
    inset: 0;
    border-radius: 3px;
    background: linear-gradient(90deg, color-mix(in srgb, var(--accent) 70%, white), var(--accent));
    transform-origin: left;
    transition: transform 140ms linear;
  }
  .bar.indet span {
    animation: indet 1.2s ease-in-out infinite;
  }
  @keyframes indet {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }
  .muted {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .host {
    color: var(--text-3);
    font-size: var(--fs-xs);
    text-align: center;
  }
</style>
