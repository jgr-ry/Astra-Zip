<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';

  let {
    title,
    subtitle,
    width = 560,
    onclose,
    children,
    footer,
    icon,
  }: {
    title: string;
    subtitle?: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    icon?: Snippet;
  } = $props();

  let panel: HTMLDivElement;
  let prevFocus: Element | null = null;

  $effect(() => {
    prevFocus = document.activeElement;
    queueMicrotask(() => {
      const first = panel?.querySelector<HTMLElement>('[data-autofocus]') ?? panel?.querySelector<HTMLElement>('input:not([type=hidden]):not([type=checkbox]), button.primary');
      first?.focus();
    });
    return () => (prevFocus as HTMLElement | null)?.focus?.();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab') {
      // keep focus inside the sheet
      const f = [...panel.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), textarea, [tabindex="0"]')].filter((el) => el.offsetParent !== null);
      if (!f.length) return;
      const first = f[0];
      const last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="scrim" transition:fade={{ duration: 180 }} role="presentation" onpointerdown={onclose}></div>
<div class="sheet-wrap">
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    bind:this={panel}
    style:width="min({width}px, calc(100vw - 32px))"
    {onkeydown}
    transition:fly={{ y: -40, duration: 320, easing: cubicOut, opacity: 0 }}
  >
    <header>
      {#if icon}<div class="icon">{@render icon()}</div>{/if}
      <div class="titles">
        <h2>{title}</h2>
        {#if subtitle}<p>{subtitle}</p>{/if}
      </div>
    </header>
    <div class="body">
      {@render children()}
    </div>
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--toolbar-h) 0 0 0;
    z-index: 300;
    background: var(--scrim);
  }
  .sheet-wrap {
    position: fixed;
    top: calc(var(--toolbar-h) - 1px);
    left: 0;
    right: 0;
    bottom: 12px;
    z-index: 301;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    pointer-events: none;
  }
  .sheet {
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    max-height: 100%;
    border-radius: 0 0 14px 14px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    outline: none;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 18px 22px 8px;
  }
  .icon {
    flex: none;
  }
  .titles {
    min-width: 0;
  }
  h2 {
    font-size: var(--fs-lg);
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  header p {
    color: var(--text-2);
    font-size: var(--fs-sm);
    margin-top: 1px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    padding: 8px 22px 16px;
    min-height: 0;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 22px 16px;
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
</style>
