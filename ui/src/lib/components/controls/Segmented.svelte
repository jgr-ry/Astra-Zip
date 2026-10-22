<script lang="ts" generics="T extends string | number">
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';

  interface Option {
    value: T;
    label: string;
    icon?: GlyphName;
    hint?: string;
    disabled?: boolean;
  }

  let {
    value = $bindable(),
    options,
    label,
    iconOnly = false,
    stretch = false,
    size = 'md',
    onchange,
  }: {
    value: T;
    options: Option[];
    label: string;
    iconOnly?: boolean;
    stretch?: boolean;
    size?: 'sm' | 'md';
    onchange?: (v: T) => void;
  } = $props();

  let el: HTMLDivElement;

  function pick(v: T) {
    value = v;
    onchange?.(v);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const enabled = options.filter((o) => !o.disabled);
    const i = enabled.findIndex((o) => o.value === value);
    const next = enabled[(i + (e.key === 'ArrowRight' ? 1 : -1) + enabled.length) % enabled.length];
    pick(next.value);
    queueMicrotask(() => (el.querySelector('[aria-checked="true"]') as HTMLElement | null)?.focus());
  }

  const index = $derived(Math.max(0, options.findIndex((o) => o.value === value)));
</script>

<div
  class="seg {size}"
  class:stretch
  class:icon-only={iconOnly}
  role="radiogroup"
  tabindex="-1"
  aria-label={label}
  bind:this={el}
  {onkeydown}
  style:--n={options.length}
  style:--i={index}
>
  <span class="thumb" aria-hidden="true"></span>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      tabindex={o.value === value ? 0 : -1}
      disabled={o.disabled}
      title={o.hint ?? (iconOnly ? o.label : undefined)}
      aria-label={iconOnly ? o.label : undefined}
      onclick={() => pick(o.value)}
    >
      {#if o.icon}<Icon name={o.icon} size={16} />{/if}
      {#if !iconOnly}<span class="truncate">{o.label}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .seg {
    position: relative;
    display: inline-grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    padding: 2px;
    border-radius: 7px;
    background: var(--fill-2);
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.04);
    isolation: isolate;
    min-width: 0;
  }
  .seg.stretch {
    display: grid;
    width: 100%;
  }
  .thumb {
    position: absolute;
    z-index: -1;
    top: 2px;
    bottom: 2px;
    left: 2px;
    width: calc((100% - 4px) / var(--n));
    transform: translateX(calc(100% * var(--i)));
    border-radius: 5.5px;
    background: var(--control);
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.12),
      0 0 0 0.5px rgba(0, 0, 0, 0.08);
    transition: transform var(--dur-2) var(--ease);
  }
  :global([data-theme='dark']) .thumb {
    background: rgba(255, 255, 255, 0.2);
  }
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 22px;
    min-width: 0;
    padding: 0 10px;
    border: 0;
    border-radius: 5.5px;
    background: transparent;
    color: var(--text-2);
    font-size: var(--fs);
    white-space: nowrap;
    transition: color var(--dur-1);
  }
  .seg.sm button {
    height: 20px;
    padding: 0 8px;
    font-size: var(--fs-sm);
  }
  .icon-only button {
    padding: 0 6px;
  }
  button[aria-checked='true'] {
    color: var(--text);
    font-weight: 500;
  }
  button:hover:not([aria-checked='true']):not(:disabled) {
    color: var(--text);
  }
  button:disabled {
    opacity: 0.4;
  }
  button + button {
    position: relative;
  }
  button + button::before {
    content: '';
    position: absolute;
    left: 0;
    top: 5px;
    bottom: 5px;
    width: 1px;
    background: var(--sep);
    opacity: 1;
    transition: opacity var(--dur-1);
  }
  button[aria-checked='true']::before,
  button[aria-checked='true'] + button::before {
    opacity: 0;
  }
</style>
