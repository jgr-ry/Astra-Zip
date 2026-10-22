<script lang="ts">
  import { tweened } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';

  let { value, size = 112, thickness = 12, label, sub }: { value: number | null; size?: number; thickness?: number; label: string; sub?: string } = $props();

  const anim = tweened(0, { duration: 700, easing: cubicOut });
  $effect(() => {
    void anim.set(Math.max(0, Math.min(1, value ?? 0)));
  });

  const r = $derived((size - thickness) / 2);
  const c = $derived(2 * Math.PI * r);
</script>

<div class="donut" style:width="{size}px" style:height="{size}px" role="img" aria-label="{label} {sub ?? ''}">
  <svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
    <circle cx={size / 2} cy={size / 2} {r} fill="none" stroke="var(--fill-2)" stroke-width={thickness} />
    <circle
      cx={size / 2}
      cy={size / 2}
      {r}
      fill="none"
      stroke="var(--accent)"
      stroke-width={thickness}
      stroke-linecap="round"
      stroke-dasharray="{c * $anim} {c}"
      transform="rotate(-90 {size / 2} {size / 2})"
      opacity={value === null ? 0 : 1}
    />
  </svg>
  <div class="center">
    <strong class="tnum">{label}</strong>
    {#if sub}<span>{sub}</span>{/if}
  </div>
</div>

<style>
  .donut {
    position: relative;
    flex: none;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    line-height: 1.1;
  }
  strong {
    font-family: var(--font-display);
    font-size: 22px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }
  span {
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
</style>
