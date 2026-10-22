<script lang="ts" generics="T extends string | number">
  import Icon from '../../icons/Icon.svelte';
  import { menu } from '../../stores/menu.svelte';

  let {
    value = $bindable(),
    options,
    label,
    onchange,
    minWidth = 0,
  }: {
    value: T;
    options: { value: T; label: string }[];
    label: string;
    onchange?: (v: T) => void;
    minWidth?: number;
  } = $props();

  const current = $derived(options.find((o) => o.value === value)?.label ?? '');

  function open(e: MouseEvent | KeyboardEvent) {
    const btn = e.currentTarget as HTMLElement;
    const r = btn.getBoundingClientRect();
    menu.open({
      x: r.left - 2,
      y: r.bottom + 4,
      anchor: btn,
      items: options.map((o) => ({
        label: o.label,
        checked: o.value === value,
        action: () => {
          value = o.value;
          onchange?.(o.value);
        },
      })),
    });
  }
</script>

<button
  type="button"
  class="select"
  aria-haspopup="menu"
  aria-label="{label}: {current}"
  style:min-width="{minWidth}px"
  onclick={open}
  onkeydown={(e) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      open(e);
    }
  }}
>
  <span class="truncate">{current}</span>
  <span class="chev"><Icon name="chevronUpDown" size={12} stroke={1.8} /></span>
</button>

<style>
  .select {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 24px;
    max-width: 100%;
    padding: 0 3px 0 9px;
    border: 0;
    border-radius: var(--r-sm);
    background: var(--control);
    box-shadow: var(--control-shadow);
    font-size: var(--fs);
    text-align: left;
  }
  .select:hover {
    background: var(--control-hover);
  }
  .select:focus-visible {
    box-shadow:
      var(--control-shadow),
      0 0 0 3px var(--focus);
  }
  .chev {
    display: grid;
    place-items: center;
    width: 17px;
    height: 17px;
    border-radius: 4px;
    background: var(--accent);
    color: var(--on-accent);
    flex: none;
  }
</style>
