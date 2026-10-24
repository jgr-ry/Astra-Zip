<script lang="ts">
  // Jobs that stopped before their end (power cut, crash, full disk, paused):
  // continue them, or settle them without losing anything.
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { i18n, t } from '../../i18n/index.svelte';
  import { pending, settleAction } from '../../stores/pending.svelte';
  import { hostBasename } from '../../util/tree';
  import type { PendingJob } from '../../api';

  const ICON: Record<PendingJob['kind'], GlyphName> = { extract: 'extract', create: 'compress', append: 'add', split: 'scissors', join: 'scissors' };

  const pct = (p: PendingJob) => (p.bytesTotal > 0 ? Math.min(1, p.bytesDone / p.bytesTotal) : 0);
</script>

{#if pending.list.length}
  <section class="pending" aria-labelledby="pending-h">
    <div class="head">
      <span class="hi"><Icon name="clock" size={17} /></span>
      <div class="ht">
        <h2 id="pending-h">{t('pending.title')}</h2>
        <span>{t('pending.text')}</span>
      </div>
    </div>
    {#each pending.list as p (p.id)}
      {@const busy = pending.busy.includes(p.id)}
      {@const settle = settleAction(p)}
      <div class="job">
        <span class="ji"><Icon name={ICON[p.kind]} size={16} stroke={1.8} /></span>
        <div class="jt">
          <strong class="truncate" title={p.archive}>{t(`pending.${p.kind}`, { name: hostBasename(p.archive) })}</strong>
          <span class="truncate" title={p.target}>
            {#if p.bytesTotal > 0}{t('pending.progress', { percent: i18n.percent(pct(p)), done: i18n.size(p.bytesDone), total: i18n.size(p.bytesTotal) })}{/if}
            {#if p.kind === 'extract'}{p.bytesTotal > 0 ? ' · ' : ''}{t('pending.to', { path: p.target })}{/if}
          </span>
          {#if p.bytesTotal > 0}
            <span class="bar" aria-hidden="true"><span style:width="{pct(p) * 100}%"></span></span>
          {/if}
          <span class="tags">
            {#if p.consuming && p.kind === 'extract'}<span class="tag">{t('pending.consuming')}</span>{/if}
            {#if p.moving}<span class="tag">{t('pending.moving')}</span>{/if}
            {#if p.needsPassword}<span class="tag"><Icon name="lock" size={11} />{t('pending.password')}</span>{/if}
          </span>
        </div>
        <div class="ja">
          <button type="button" class="btn sm" disabled={busy} onclick={() => pending.settle(p)}>{t(`pending.${settle}`)}</button>
          {#if p.kind !== 'append'}
            <button type="button" class="btn sm primary" disabled={busy} onclick={() => pending.resume(p)}>{t('pending.resume')}</button>
          {/if}
        </div>
      </div>
    {/each}
  </section>
{/if}

<style>
  .pending {
    display: grid;
    gap: 8px;
    margin-bottom: 16px;
    padding: 12px;
    border-radius: var(--r-md);
    background: color-mix(in srgb, var(--accent) 7%, var(--bg-content));
    box-shadow: inset 0 0 0 var(--hair) color-mix(in srgb, var(--accent) 30%, transparent);
  }
  .head {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }
  .hi {
    color: var(--accent-text);
    margin-top: 1px;
  }
  .ht {
    display: grid;
    gap: 2px;
  }
  .ht h2 {
    font-size: var(--fs);
    font-weight: 700;
  }
  .ht span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .job {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border-radius: var(--r-sm);
    background: var(--bg-content);
  }
  .ji {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: 8px;
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .jt {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 3px;
  }
  .jt > span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .bar {
    display: block;
    height: 4px;
    border-radius: 2px;
    background: var(--fill);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tags:empty {
    display: none;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--fill);
    color: var(--text-2);
    font-size: var(--fs-xs, 11px);
  }
  .ja {
    display: flex;
    gap: 6px;
    flex: none;
  }
</style>
