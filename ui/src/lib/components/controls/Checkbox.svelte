<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    checked = $bindable(false),
    disabled = false,
    children,
    onchange,
  }: { checked?: boolean; disabled?: boolean; children: Snippet; onchange?: (v: boolean) => void } = $props();
</script>

<label class="cb" class:disabled>
  <input
    type="checkbox"
    bind:checked
    {disabled}
    onchange={() => onchange?.(checked)}
  />
  <span class="box" aria-hidden="true">
    <svg viewBox="0 0 12 12" width="10" height="10"><path d="M2.5 6.3 5 8.6l4.6-5.2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
  </span>
  <span class="text">{@render children()}</span>
</label>

<style>
  .cb {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .cb.disabled {
    opacity: 0.45;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .box {
    flex: none;
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border-radius: 4px;
    background: var(--control);
    box-shadow:
      inset 0 0 0 0.5px var(--field-border),
      0 0.5px 1px rgba(0, 0, 0, 0.08);
    color: transparent;
    transition: background var(--dur-1);
  }
  input:checked + .box {
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: none;
  }
  input:focus-visible + .box {
    box-shadow: 0 0 0 3px var(--focus);
  }
  .text {
    min-width: 0;
  }
</style>
