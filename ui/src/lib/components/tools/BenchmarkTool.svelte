<script lang="ts">
  import { onMount } from 'svelte';
  import { tweened } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import ToolPage from './ToolPage.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { api, type BenchResult } from '../../api';
  import { jobs, fraction } from '../../stores/jobs.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { reportError } from '../../stores/actions';

  let result = $state<BenchResult | null>(null);
  let jobId = $state<number | null>(null);
  const grow = tweened(0, { duration: 900, easing: cubicOut });

  const job = $derived(jobId === null ? null : jobs.get(jobId));
  const running = $derived(!!job && job.status !== 'done' && job.status !== 'error');

  const maxSpeed = $derived(result ? Math.max(...result.rows.flatMap((r) => [r.compressMBs, r.decompressMBs])) : 1);
  const best = $derived(result ? result.rows.reduce((a, b) => (b.compressMBs > a.compressMBs ? b : a)) : null);

  // log scale keeps slow codecs visible next to multi-GB/s ones
  const scale = (v: number) => Math.log10(1 + v) / Math.log10(1 + maxSpeed);
  const mbs = (v: number) => `${i18n.num(v, v < 100 ? 1 : 0)} MB/s`;

  async function run() {
    result = null;
    grow.set(0, { duration: 0 });
    try {
      const id = await api.benchmark(5);
      jobId = id;
      const r = await jobs.track<BenchResult>(id, 'benchmark', '', { silent: true });
      result = r;
      void grow.set(1);
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      jobId = null;
    }
  }

  onMount(() => {
    if (ui.demo === 'benchmark') void run();
    // Leaving the tool stops the benchmark: nothing would show the result.
    return () => {
      if (jobId !== null && running) void jobs.cancel(jobId);
    };
  });
</script>

<ToolPage title={t('bench.title')} text={t('bench.text')} icon="gauge" tint="#5856d6" wide>
  {#if result && best}
    <div class="headline">
      <span class="star" aria-hidden="true"><Icon name="star" size={18} stroke={0} /></span>
      <h2>{t('bench.headline', { speed: mbs(best.compressMBs), threads: result.threads })}</h2>
    </div>
  {/if}

  <div class="group card">
    {#if running}
      <div class="running">
        <span class="spin" aria-hidden="true"></span>
        <div class="rt">
          <strong>{t('bench.running')}</strong>
          <span class="truncate">{job?.progress?.current ?? ''}</span>
        </div>
        <div class="bar"><span style:transform="scaleX({fraction(job?.progress ?? null)})"></span></div>
        <button type="button" class="btn" onclick={() => jobId !== null && jobs.cancel(jobId)}>{t('common.cancel')}</button>
      </div>
    {:else if result}
      <div class="legend">
        <span class="codec-h">{t('bench.codec')}</span>
        <span class="keys"><span><i class="c"></i>{t('bench.compress')}</span><span><i class="d"></i>{t('bench.decompress')}</span></span>
        <span class="r">{t('bench.ratio')}</span>
      </div>
      {#each result.rows as r, i (r.codec + r.level)}
        <div class="brow" style:--delay="{i * 70}ms">
          <div class="codec">
            <strong>{r.codec}</strong>
            <span>{r.level}</span>
          </div>
          <div class="bars">
            <div class="b">
              <span class="fill c" style:width="{scale(r.compressMBs) * $grow * 100}%"></span>
              <span class="val tnum">{mbs(r.compressMBs)}</span>
            </div>
            <div class="b">
              <span class="fill d" style:width="{scale(r.decompressMBs) * $grow * 100}%"></span>
              <span class="val tnum">{mbs(r.decompressMBs)}</span>
            </div>
          </div>
          <div class="ratio tnum">{i18n.percent(r.ratio, 1)}</div>
        </div>
      {/each}
    {:else}
      <div class="empty">
        <Icon name="cpu" size={28} stroke={1.4} />
        <p>{t('bench.empty')}</p>
      </div>
    {/if}
  </div>

  <div class="actions">
    <button type="button" class="btn lg primary" disabled={running} onclick={run}>
      <Icon name="gauge" size={15} />{result ? t('bench.runAgain') : t('bench.run')}
    </button>
  </div>
</ToolPage>

<style>
  .headline {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .headline h2 {
    font-size: var(--fs-xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .star {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(160deg, #7b68ff, #4b33d6);
  }
  .star :global(path) {
    fill: currentColor;
  }
  .card {
    padding: 14px 16px;
  }
  .legend {
    display: grid;
    grid-template-columns: 150px 1fr 96px;
    gap: 14px;
    margin-bottom: 6px;
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .keys {
    gap: 16px !important;
  }
  .legend .r {
    justify-content: flex-end;
    white-space: nowrap;
  }
  .legend i {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  i.c,
  .fill.c {
    background: linear-gradient(90deg, color-mix(in srgb, var(--accent) 70%, white), var(--accent));
  }
  i.d,
  .fill.d {
    background: linear-gradient(90deg, #a78bfa, #7c4dff);
  }
  .brow {
    display: grid;
    grid-template-columns: 150px 1fr 96px;
    gap: 14px;
    align-items: center;
    padding: 9px 0;
    animation: rowin 420ms var(--ease) both;
    animation-delay: var(--delay);
  }
  .brow + .brow {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  @keyframes rowin {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .codec {
    display: grid;
  }
  .codec strong {
    font-weight: 600;
  }
  .codec span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .bars {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .b {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 12px;
  }
  .fill {
    display: block;
    height: 10px;
    border-radius: 5px;
    min-width: 4px;
  }
  .val {
    font-size: var(--fs-sm);
    color: var(--text-2);
    white-space: nowrap;
  }
  .ratio {
    text-align: right;
    font-weight: 600;
  }
  .running {
    display: grid;
    grid-template-columns: auto 1fr auto;
    grid-template-rows: auto auto;
    align-items: center;
    gap: 6px 12px;
    padding: 8px 0;
  }
  .rt {
    display: grid;
    min-width: 0;
  }
  .rt span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .running .bar {
    grid-column: 1 / -1;
    height: 5px;
    border-radius: 3px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .running .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 140ms linear;
  }
  .spin {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2.4px solid var(--fill-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 4px;
    color: var(--text-3);
  }
  .empty p {
    color: var(--text-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
