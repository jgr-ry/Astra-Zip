<script lang="ts">
  import Dialog from './Dialog.svelte';
  import PasswordField from '../controls/PasswordField.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';
  import { toAzError } from '../../api';
  import { passwords } from '../../stores/passwords.svelte';
  import { errorMessage } from '../../stores/actions';

  const p = $derived(ui.passwordDialog!);
  let value = $state('');
  let reveal = $state(false);
  let wrong = $state(false);
  let shake = $state(0);
  let busy = $state(false);
  let remember = $state(false);
  /** A failure that isn't about the password (damaged archive, disk error…). */
  let problem = $state<string | null>(null);

  // demo hook: show the wrong-password state straight away
  $effect(() => {
    if (ui.demo === 'password-wrong') {
      value = 'contraseña';
      wrong = true;
    }
  });

  async function submit() {
    if (!value || busy) return;
    busy = true;
    try {
      await p.attempt(value);
      if (remember && passwords.supported) void passwords.add(value);
      p.resolve(true);
    } catch (e) {
      const err = toAzError(e);
      shake++;
      if (err.kind === 'wrongPassword' || err.kind === 'passwordRequired') {
        wrong = true;
        problem = null;
      } else {
        // The password may well be right: say what really went wrong.
        wrong = false;
        problem = err.message ? `${errorMessage(err)}: ${err.message}` : errorMessage(err);
      }
    } finally {
      busy = false;
    }
  }
</script>

<Dialog label={t('password.title', { name: p.name })} width={380} {shake} onclose={() => p.resolve(false)}>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <div class="top">
      <div class="lock"><Icon name="lockFill" size={26} /></div>
      <div>
        <h2>{t('password.title', { name: p.name })}</h2>
        <p>{t('password.text')}</p>
      </div>
    </div>
    <div class="field-wrap">
      <PasswordField
        label={t('password.label')}
        placeholder={t('password.label')}
        bind:value
        bind:reveal
        invalid={wrong}
        autofocus
        autocomplete="current-password"
        oninput={() => {
          wrong = false;
          problem = null;
        }}
      />
      <div class="msg" aria-live="assertive">{wrong ? t('password.wrong') : (problem ?? '')}</div>
      <div class="checks">
        <Checkbox bind:checked={reveal}>{t('password.show')}</Checkbox>
        {#if passwords.supported}
          <Checkbox bind:checked={remember}>{t('password.remember')}</Checkbox>
        {/if}
      </div>
    </div>
    <div class="buttons">
      <button type="button" class="btn lg" onclick={() => p.resolve(false)}>{t('common.cancel')}</button>
      <button type="submit" class="btn lg primary" disabled={!value || busy}>{t('password.submit')}</button>
    </div>
  </form>
</Dialog>

<style>
  .top {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .lock {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 13px;
    color: #fff;
    background: linear-gradient(180deg, #ffcc4d, #f0a400);
    box-shadow:
      inset 0 0.5px 0 rgba(255, 255, 255, 0.5),
      0 2px 6px rgba(240, 164, 0, 0.35);
  }
  h2 {
    font-size: var(--fs-md);
    font-weight: 700;
    line-height: 1.3;
    word-break: break-word;
  }
  p {
    margin-top: 3px;
    color: var(--text-2);
    font-size: var(--fs-sm);
    line-height: 1.4;
  }
  .field-wrap {
    display: grid;
    gap: 6px;
    margin-top: 16px;
  }
  .msg {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-sm);
  }
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
</style>
