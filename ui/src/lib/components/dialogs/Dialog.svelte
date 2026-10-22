<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';

  let {
    label,
    width = 380,
    onclose,
    children,
    shake = 0,
  }: { label: string; width?: number; onclose?: () => void; children: Snippet; shake?: number } = $props();

  let panel: HTMLDivElement;
  let shaking = $state(false);

  $effect(() => {
    const prev = document.activeElement as HTMLElement | null;
    queueMicrotask(() => {
      const el = panel?.querySelector<HTMLElement>('[data-autofocus]') ?? panel?.querySelector<HTMLElement>('input:not([type=checkbox]), button.primary');
      el?.focus();
    });
    return () => prev?.focus?.();
  });

  $effect(() => {
    if (!shake) return;
    shaking = false;
    requestAnimationFrame(() => (shaking = true));
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && onclose) {
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab') {
      const f = [...panel.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), [tabindex="0"]')];
      if (!f.length) return;
      if (e.shiftKey && document.activeElement === f[0]) {
        e.preventDefault();
        f[f.length - 1].focus();
      } else if (!e.shiftKey && document.activeElement === f[f.length - 1]) {
        e.preventDefault();
        f[0].focus();
      }
    }
  }
</script>

<div class="scrim" transition:fade={{ duration: 160 }}></div>
<div class="center">
  <div
    class="dialog"
    class:shaking
    role="alertdialog"
    aria-modal="true"
    aria-label={label}
    tabindex="-1"
    bind:this={panel}
    style:width="min({width}px, calc(100vw - 32px))"
    {onkeydown}
    onanimationend={() => (shaking = false)}
    transition:scale={{ start: 0.94, duration: 220, easing: cubicOut, opacity: 0 }}
  >
    {@render children()}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 600;
    background: var(--scrim);
  }
  .center {
    position: fixed;
    inset: 0;
    z-index: 601;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .dialog {
    pointer-events: auto;
    padding: 20px;
    border-radius: 14px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    outline: none;
  }
  .shaking {
    animation: shake 420ms cubic-bezier(0.36, 0.07, 0.19, 0.97);
  }
  @keyframes shake {
    10%,
    90% {
      transform: translateX(-2px);
    }
    20%,
    80% {
      transform: translateX(4px);
    }
    30%,
    50%,
    70% {
      transform: translateX(-8px);
    }
    40%,
    60% {
      transform: translateX(8px);
    }
  }
</style>
