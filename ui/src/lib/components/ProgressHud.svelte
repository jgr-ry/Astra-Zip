<script lang="ts">
  import { fly } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../icons/Icon.svelte';
  import FileIcon from '../icons/FileIcon.svelte';
  import { jobs, fraction, type Job } from '../stores/jobs.svelte';
  import { i18n, t, type MessageKey } from '../i18n/index.svelte';
  import { eta } from '../util/format';
  import { extension } from '../util/tree';

  let { standalone = false }: { standalone?: boolean } = $props();

  const visible = $derived(jobs.visible);

  function title(j: Job) {
    return t(`progress.${j.kind}` as MessageKey, { name: j.name });
  }

  function current(j: Job) {
    const c = j.progress?.current ?? '';
    const i = Math.max(c.lastIndexOf('/'), c.lastIndexOf('\\'));
    return i >= 0 ? c.slice(i + 1) : c;
  }
</script>

<div class="hud" class:standalone aria-live="polite">
  {#each visible as j (j.id)}
    {@const p = j.progress}
    {@const f = fraction(p)}
    {@const remaining = p ? eta(p.bytesDone, p.bytesTotal, p.speed) : null}
    <div class="card-wrap" animate:flip={{ duration: 260, easing: cubicOut }} transition:fly={{ y: 24, duration: 280, easing: cubicOut }}>
      {#if j.collapsed && !standalone}
        <button type="button" class="pill" onclick={() => jobs.toggleCollapsed(j.id)} title={t('progress.expand')}>
          <svg class="ring" width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
            <circle cx="9" cy="9" r="7" fill="none" stroke="var(--fill-3)" stroke-width="2.4" />
            <circle
              cx="9"
              cy="9"
              r="7"
              fill="none"
              stroke="var(--accent)"
              stroke-width="2.4"
              stroke-linecap="round"
              stroke-dasharray="{44 * f} 44"
              transform="rotate(-90 9 9)"
            />
          </svg>
          <span class="truncate">{j.name}</span>
          <span class="pct tnum">{i18n.percent(f)}</span>
        </button>
      {:else}
        <div class="card" role="group" aria-label={title(j)}>
          <div class="top">
            <span class="ico">
              {#if j.kind === 'compress'}
                <FileIcon kind="archive" size={30} ext={extension(j.name)} sfx />
              {:else if j.kind === 'extract'}
                <FileIcon kind="folder" size={30} />
              {:else}
                <span class="gl"><Icon name={j.kind === 'scan' ? 'shield' : j.kind === 'find' ? 'search' : j.kind === 'test' ? 'test' : j.kind === 'hash' ? 'hash' : j.kind === 'benchmark' ? 'gauge' : j.kind === 'repair' ? 'wrench' : j.kind === 'split' || j.kind === 'join' ? 'scissors' : 'convert'} size={17} /></span>
              {/if}
            </span>
            <div class="head">
              <strong class="truncate" title={title(j)}>{title(j)}</strong>
              <span class="sub truncate">
                {#if j.status === 'conflict'}
                  {t('progress.waiting')}
                {:else if p}
                  {i18n.size(p.bytesDone)} / {i18n.size(p.bytesTotal)}{#if p.speed > 0}{' · '}{i18n.speed(p.speed)}{/if}
                {:else}
                  {t('progress.preparing')}
                {/if}
              </span>
            </div>
            {#if !standalone}
              <button type="button" class="ib" title={t('progress.collapse')} aria-label={t('progress.collapse')} onclick={() => jobs.toggleCollapsed(j.id)}>
                <Icon name="minus" size={13} stroke={1.8} />
              </button>
            {/if}
            <button type="button" class="ib stop" title={t(j.pausable ? 'progress.pause' : 'progress.cancel')} aria-label={t(j.pausable ? 'progress.pause' : 'progress.cancel')} onclick={() => jobs.cancel(j.id)} disabled={j.status === 'done'}>
              <Icon name="xCircle" size={16} />
            </button>
          </div>

          <div
            class="bar"
            class:paused={j.status === 'conflict'}
            class:indet={!p}
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(f * 100)}
          >
            <span class="fill" style:transform="scaleX({p ? Math.max(0.01, f) : 0.3})"></span>
          </div>

          <div class="meta">
            <span class="file truncate" title={p?.current}>{current(j) || ' '}</span>
            <span class="tnum right">
              {#if p && p.filesTotal > 1}{t('progress.filesOf', { done: i18n.num(p.filesDone), total: i18n.num(p.filesTotal) })}{' · '}{/if}
              {#if remaining !== null && j.status === 'running'}{t('progress.remaining', { time: i18n.duration(remaining) })}{' · '}{/if}
              <b>{i18n.percent(f)}</b>
            </span>
          </div>
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .hud {
    position: fixed;
    right: 16px;
    bottom: 40px;
    z-index: 500;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    pointer-events: none;
  }
  .hud.standalone {
    position: static;
    align-items: stretch;
    width: 100%;
  }
  .card-wrap {
    pointer-events: auto;
  }
  .card {
    width: 340px;
    padding: 12px 12px 10px;
    border-radius: 14px;
    background: var(--material-hud);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-pop);
  }
  .standalone .card {
    width: 100%;
    box-shadow: none;
    background: transparent;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .ico {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
  }
  .gl {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 80%, white), var(--accent));
  }
  .head {
    flex: 1;
    min-width: 0;
    display: grid;
    line-height: 1.3;
  }
  .head strong {
    font-weight: 600;
  }
  .sub {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .ib {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-3);
    flex: none;
  }
  .ib:hover:not(:disabled) {
    background: var(--fill-2);
    color: var(--text);
  }
  .ib.stop:hover:not(:disabled) {
    color: var(--danger);
  }
  .bar {
    position: relative;
    height: 5px;
    margin: 10px 0 7px;
    border-radius: 3px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .fill {
    position: absolute;
    inset: 0;
    border-radius: 3px;
    background: linear-gradient(90deg, color-mix(in srgb, var(--accent) 70%, white), var(--accent));
    transform-origin: left;
    transition: transform 140ms linear;
  }
  .fill::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.45), transparent);
    animation: sheen 1.6s ease-in-out infinite;
    transform: translateX(-100%);
  }
  .paused .fill {
    background: var(--orange);
  }
  .paused .fill::after,
  .indet .fill::after {
    animation: none;
  }
  .indet .fill {
    animation: indet 1.2s ease-in-out infinite;
  }
  @keyframes sheen {
    to {
      transform: translateX(100%);
    }
  }
  @keyframes indet {
    0% {
      left: -30%;
    }
    100% {
      left: 100%;
    }
  }
  .meta {
    display: flex;
    gap: 10px;
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .file {
    flex: 1;
  }
  .right {
    flex: none;
  }
  .right b {
    color: var(--text);
    font-weight: 600;
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 260px;
    height: 32px;
    padding: 0 12px 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--material-hud);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-pop);
    font-size: var(--fs-sm);
    font-weight: 500;
  }
  .ring circle:last-child {
    transition: stroke-dasharray 140ms linear;
  }
  .pct {
    color: var(--text-2);
  }
</style>
