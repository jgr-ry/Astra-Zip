<script lang="ts">
  import { fly } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../icons/Icon.svelte';
  import { toasts } from '../stores/toasts.svelte';
  import { t } from '../i18n/index.svelte';
</script>

<div class="toasts" role="status" aria-live="polite">
  {#each toasts.list as toast (toast.id)}
    <div
      class="toast {toast.tone}"
      role={toast.tone === 'error' ? 'alert' : undefined}
      animate:flip={{ duration: 240, easing: cubicOut }}
      in:fly={{ y: 16, duration: 280, easing: cubicOut }}
      out:fly={{ y: 8, duration: 180 }}
      onpointerenter={() => toasts.hold(toast.id)}
      onpointerleave={() => toasts.release(toast.id)}
    >
      <span class="ic">
        <Icon name={toast.tone === 'success' ? 'checkCircle' : toast.tone === 'error' ? 'warning' : 'info'} size={18} />
      </span>
      <div class="msg">
        <span class="title">{toast.message}</span>
        {#if toast.detail}<span class="detail">{toast.detail}</span>{/if}
      </div>
      {#if toast.action}
        <button
          type="button"
          class="act"
          onclick={() => {
            toast.action!.run();
            toasts.dismiss(toast.id);
          }}>{toast.action.label}</button
        >
      {/if}
      <button type="button" class="x" aria-label={t('common.close')} onclick={() => toasts.dismiss(toast.id)}>
        <Icon name="close" size={11} stroke={2} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    left: 50%;
    bottom: 40px;
    transform: translateX(-50%);
    z-index: 700;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    pointer-events: none;
    width: max-content;
    max-width: calc(100vw - 32px);
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    max-width: 520px;
    padding: 6px 8px 6px 12px;
    border-radius: 12px;
    background: var(--material-hud);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-pop);
  }
  .ic {
    display: grid;
    flex: none;
  }
  .success .ic {
    color: var(--success);
  }
  .error .ic {
    color: var(--danger);
  }
  .info .ic {
    color: var(--accent);
  }
  .msg {
    display: grid;
    min-width: 0;
  }
  .title {
    font-weight: 550;
  }
  .detail {
    color: var(--text-2);
    font-size: var(--fs-sm);
    white-space: pre-line;
    max-height: 4.2em;
    overflow: hidden;
  }
  .act {
    flex: none;
    height: 24px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: var(--accent-tint);
    color: var(--accent-text);
    font-weight: 550;
    font-size: var(--fs-sm);
  }
  .act:hover {
    background: var(--accent-tint-2);
  }
  .x {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-3);
    flex: none;
  }
  .x:hover {
    background: var(--fill-2);
    color: var(--text);
  }
</style>
