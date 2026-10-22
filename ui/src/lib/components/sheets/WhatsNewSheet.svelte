<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../../icons/Icon.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';
  import { api } from '../../api';

  const w = $derived(ui.whatsNew!);
  const ICONS = ['archive', 'wrench', 'globe', 'star', 'gauge', 'shield'] as const;
  const TINTS = ['#5b45e0', '#ff9500', '#0a84ff', '#bf5af2', '#34c759', '#30b0c7'];

  function close() {
    ui.whatsNew = null;
    void api.whatsNewSeen().catch(() => {});
  }

  let btn = $state<HTMLButtonElement>();
  $effect(() => {
    queueMicrotask(() => btn?.focus());
  });
</script>

<div class="scrim" transition:fade={{ duration: 180 }}></div>
<div class="center">
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-label={t('whatsNew.title', { version: w.version })}
    tabindex="-1"
    onkeydown={(e) => {
      if (e.key === 'Escape') close();
    }}
    transition:scale={{ start: 0.94, duration: 280, easing: cubicOut, opacity: 0 }}
  >
    <div class="top">
      <img src="/icon.svg" alt="" width="76" height="76" />
      <h2>{t('whatsNew.title', { version: w.version })}</h2>
    </div>
    <ul>
      {#each w.items as item, i (i)}
        <li style:--d="{120 + i * 80}ms">
          <span class="ico" style:--tint={TINTS[i % TINTS.length]}><Icon name={ICONS[i % ICONS.length]} size={17} stroke={1.7} /></span>
          <span>{item}</span>
        </li>
      {/each}
    </ul>
    <button type="button" class="btn lg primary" bind:this={btn} onclick={close}>{t('whatsNew.ok')}</button>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 650;
    background: var(--scrim);
  }
  .center {
    position: fixed;
    inset: 0;
    z-index: 651;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .sheet {
    pointer-events: auto;
    width: min(500px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    padding: 30px 30px 24px;
    border-radius: 18px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    display: grid;
    gap: 20px;
    outline: none;
  }
  .top {
    display: grid;
    justify-items: center;
    gap: 12px;
    text-align: center;
  }
  .top img {
    filter: drop-shadow(0 8px 18px rgba(60, 30, 180, 0.3));
  }
  h2 {
    font-size: var(--fs-xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  li {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    line-height: 1.45;
    animation: rise 420ms var(--ease) both;
    animation-delay: var(--d);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  .ico {
    display: grid;
    place-items: center;
    flex: none;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 78%, white), var(--tint));
  }
  .btn {
    width: 100%;
  }
</style>
