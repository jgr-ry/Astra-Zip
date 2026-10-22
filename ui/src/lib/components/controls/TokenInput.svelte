<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import { t } from '../../i18n/index.svelte';

  let {
    tokens = $bindable([]),
    placeholder = '',
    label,
    suggestions = [],
  }: { tokens?: string[]; placeholder?: string; label: string; suggestions?: string[] } = $props();

  let draft = $state('');
  let input: HTMLInputElement;

  function commit() {
    const parts = draft
      .split(/[,;\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (parts.length) tokens = [...new Set([...tokens, ...parts])];
    draft = '';
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ',' || e.key === 'Tab') {
      if (draft.trim()) {
        e.preventDefault();
        commit();
      }
    } else if (e.key === 'Backspace' && !draft && tokens.length) {
      tokens = tokens.slice(0, -1);
    }
  }

  const unused = $derived(suggestions.filter((s) => !tokens.includes(s)));
</script>

<div class="wrap">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="tokens field" onclick={() => input.focus()}>
    {#each tokens as tok (tok)}
      <span class="tok mono">
        {tok}
        <button type="button" aria-label="{t('common.remove')} {tok}" onclick={() => (tokens = tokens.filter((x) => x !== tok))}>
          <Icon name="close" size={10} stroke={2} />
        </button>
      </span>
    {/each}
    <input
      bind:this={input}
      bind:value={draft}
      {onkeydown}
      onblur={commit}
      placeholder={tokens.length ? '' : placeholder}
      aria-label={label}
      spellcheck="false"
    />
  </div>
  {#if unused.length}
    <div class="sugg">
      {#each unused as s (s)}
        <button type="button" class="chip mono" onclick={() => (tokens = [...tokens, s])}>
          <Icon name="plus" size={10} stroke={2} />{s}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .wrap {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  .tokens {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    height: auto;
    min-height: 26px;
    padding: 3px 4px;
    cursor: text;
  }
  .tokens:focus-within {
    box-shadow: 0 0 0 3px var(--focus);
    border-color: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  .tok {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 19px;
    padding: 0 3px 0 7px;
    border-radius: 5px;
    background: var(--accent-tint);
    color: var(--accent-text);
    font-size: var(--fs-sm);
  }
  .tok button {
    display: grid;
    place-items: center;
    width: 15px;
    height: 15px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    opacity: 0.7;
  }
  .tok button:hover {
    opacity: 1;
    background: var(--accent-tint);
  }
  input {
    flex: 1;
    min-width: 90px;
    height: 19px;
    border: 0;
    background: transparent;
    outline: none;
    padding: 0 4px;
    font-size: var(--fs);
  }
  input::placeholder {
    color: var(--text-3);
  }
  .sugg {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 19px;
    padding: 0 7px 0 5px;
    border: 0;
    border-radius: 5px;
    background: var(--fill);
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .chip:hover {
    background: var(--fill-2);
    color: var(--text);
  }
</style>
