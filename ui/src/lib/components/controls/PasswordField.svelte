<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import { t } from '../../i18n/index.svelte';

  let {
    value = $bindable(''),
    placeholder = '',
    id,
    label,
    invalid = false,
    autofocus = false,
    reveal = $bindable(false),
    autocomplete = 'new-password',
    oninput,
  }: {
    value?: string;
    placeholder?: string;
    id?: string;
    label: string;
    invalid?: boolean;
    autofocus?: boolean;
    reveal?: boolean;
    autocomplete?: 'new-password' | 'current-password' | 'off';
    oninput?: () => void;
  } = $props();

  let input: HTMLInputElement;
  $effect(() => {
    if (autofocus) input.focus();
  });
</script>

<div class="pw" class:invalid>
  <input
    bind:this={input}
    {id}
    class="field"
    class:invalid
    type={reveal ? 'text' : 'password'}
    bind:value
    {placeholder}
    aria-label={label}
    aria-invalid={invalid}
    {autocomplete}
    spellcheck="false"
    {oninput}
  />
  <button
    type="button"
    class="eye"
    aria-pressed={reveal}
    title={reveal ? t('compress.hidePassword') : t('compress.showPassword')}
    aria-label={reveal ? t('compress.hidePassword') : t('compress.showPassword')}
    onclick={() => (reveal = !reveal)}
  >
    <Icon name={reveal ? 'eyeOff' : 'eye'} size={15} />
  </button>
</div>

<style>
  .pw {
    position: relative;
    display: flex;
    min-width: 0;
  }
  input {
    flex: 1;
    padding-right: 30px;
    width: 100%;
  }
  .eye {
    position: absolute;
    right: 3px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 22px;
    height: 20px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-2);
  }
  .eye:hover {
    color: var(--text);
    background: var(--fill);
  }
</style>
