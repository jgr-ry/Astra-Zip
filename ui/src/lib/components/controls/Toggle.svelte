<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    disabled = false,
    size = 'md',
    onchange,
  }: { checked?: boolean; label: string; disabled?: boolean; size?: 'sm' | 'md'; onchange?: (v: boolean) => void } = $props();

  function toggle() {
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button
  type="button"
  role="switch"
  class="toggle {size}"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={toggle}
>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    --w: 38px;
    --h: 22px;
    position: relative;
    flex: none;
    width: var(--w);
    height: var(--h);
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--toggle-off);
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.06);
    transition: background var(--dur-2) var(--ease);
  }
  .toggle.sm {
    --w: 30px;
    --h: 18px;
  }
  .toggle[aria-checked='true'] {
    background: var(--accent);
  }
  .toggle:disabled {
    opacity: 0.45;
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: calc(var(--h) - 4px);
    height: calc(var(--h) - 4px);
    border-radius: 50%;
    background: var(--knob);
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.2),
      0 0 0 0.5px rgba(0, 0, 0, 0.06);
    transition: transform var(--dur-2) var(--ease);
  }
  .toggle[aria-checked='true'] .knob {
    transform: translateX(calc(var(--w) - var(--h)));
  }
  .toggle:active:not(:disabled) .knob {
    width: calc(var(--h) + 1px);
  }
  .toggle[aria-checked='true']:active:not(:disabled) .knob {
    transform: translateX(calc(var(--w) - var(--h) - 5px));
  }
</style>
