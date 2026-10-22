<script lang="ts">
  import { onMount } from 'svelte';
  import ToolPage from './ToolPage.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import { api, type HashResult } from '../../api';
  import { jobs } from '../../stores/jobs.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { copyText, reportError } from '../../stores/actions';
  import { kindOfName } from '../../util/filetypes';
  import { hostBasename } from '../../util/tree';

  let results = $state<HashResult[]>([]);
  let busy = $state(false);
  let compare = $state('');
  let copied = $state<string | null>(null);
  let dragOver = $state(0);

  const ALGOS = [
    { key: 'crc32', label: 'CRC32' },
    { key: 'sha256', label: 'SHA-256' },
    { key: 'blake3', label: 'BLAKE3' },
  ] as const;

  const needle = $derived(compare.trim().toLowerCase().replace(/^0x/, ''));
  const match = $derived.by(() => {
    if (needle.length < 8) return null;
    for (const r of results)
      for (const a of ALGOS) if (r[a.key].toLowerCase() === needle) return { path: r.path, algo: a.label, key: a.key };
    return false;
  });

  async function hash(paths: string[]) {
    if (!paths.length) return;
    busy = true;
    try {
      const r = await jobs.run<HashResult[]>(() => api.hashFiles(paths), 'hash', '', { silent: false });
      const seen = new Set(r.map((x) => x.path));
      results = [...results.filter((x) => !seen.has(x.path)), ...r];
    } catch (e) {
      reportError(e, t('toast.failed'));
    } finally {
      busy = false;
    }
  }

  async function pick() {
    const r = await api.pickOpen({ title: t('checksums.pick'), multiple: true });
    if (r?.length) await hash(r);
  }

  async function copy(v: string) {
    if (await copyText(v)) {
      copied = v;
      setTimeout(() => copied === v && (copied = null), 1400);
    }
  }

  onMount(() => {
    const h = (e: Event) => void hash((e as CustomEvent<string[]>).detail);
    window.addEventListener('astra:checksums-drop', h);
    if (ui.demo === 'checksums') {
      void hash(['C:\\Users\\JoseGR\\Downloads\\ubuntu-24.04-desktop-amd64.iso', 'C:\\Users\\JoseGR\\Downloads\\Proyecto Aurora.zip']).then(() => {
        compare = results[0]?.sha256 ?? '';
      });
    }
    return () => window.removeEventListener('astra:checksums-drop', h);
  });
</script>

<ToolPage title={t('checksums.title')} text={t('checksums.text')} icon="hash" tint="#8e8e93" wide>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="drop"
    class:over={dragOver > 0 || ui.dragging}
    ondragenter={(e) => {
      e.preventDefault();
      dragOver++;
    }}
    ondragover={(e) => e.preventDefault()}
    ondragleave={() => dragOver--}
    ondrop={(e) => {
      e.preventDefault();
      dragOver = 0;
    }}
  >
    <Icon name="drop" size={20} />
    <span>{t('checksums.drop')} <button type="button" class="link" onclick={pick}>{t('checksums.pick')}</button></span>
    {#if busy}<span class="spin" aria-hidden="true"></span>{/if}
  </div>

  {#if results.length}
    <div class="group table">
      {#each results as r (r.path)}
        <div class="file">
          <div class="fh">
            <FileIcon kind={kindOfName(hostBasename(r.path))} size={22} />
            <strong class="truncate" title={r.path}>{hostBasename(r.path)}</strong>
            <span class="sz tnum">{i18n.size(r.size)}</span>
            <button type="button" class="tb rm" aria-label={t('common.remove')} onclick={() => (results = results.filter((x) => x !== r))}>
              <Icon name="close" size={12} />
            </button>
          </div>
          {#if r.error}
            <p class="err">{r.error}</p>
          {:else}
            {#each ALGOS as a (a.key)}
              {@const v = r[a.key]}
              {@const hit = match && match.path === r.path && match.key === a.key}
              <div class="hrow" class:hit>
                <span class="algo">{a.label}</span>
                <code class="mono">{v}</code>
                <button type="button" class="copy" aria-label="{t('common.copy')} {a.label}" title={t('common.copy')} onclick={() => copy(v)}>
                  <Icon name={copied === v ? 'check' : 'copy'} size={14} />
                </button>
              </div>
            {/each}
          {/if}
        </div>
      {/each}
    </div>

    <div class="cmp">
      <label for="cmp" class="group-title">{t('checksums.compare')}</label>
      <div class="cmp-field" class:ok={match} class:no={match === false}>
        <input id="cmp" class="field mono" bind:value={compare} placeholder={t('checksums.comparePlaceholder')} spellcheck="false" />
        {#if match}
          <span class="verdict ok"><Icon name="checkCircle" size={15} />{t('checksums.match', { algo: match.algo, name: hostBasename(match.path) })}</span>
        {:else if match === false}
          <span class="verdict no"><Icon name="xCircle" size={15} />{t('checksums.noMatch')}</span>
        {/if}
      </div>
    </div>
    <div class="actions">
      <button type="button" class="btn" onclick={() => ((results = []), (compare = ''))}>{t('checksums.clear')}</button>
    </div>
  {/if}
</ToolPage>

<style>
  .drop {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    height: 84px;
    border-radius: 12px;
    border: 1.5px dashed var(--sep-strong);
    color: var(--text-2);
    background: var(--bg-group);
    transition:
      background var(--dur-1),
      border-color var(--dur-1);
  }
  .drop.over {
    border-color: var(--accent);
    background: var(--accent-tint);
    border-style: solid;
  }
  .link {
    border: 0;
    padding: 0;
    background: none;
    color: var(--accent-text);
    font-weight: 550;
  }
  .link:hover {
    text-decoration: underline;
  }
  .spin {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--fill-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .table {
    padding: 0;
  }
  .file {
    padding: 10px 12px 8px;
  }
  .file + .file {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .fh {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
  }
  .fh strong {
    flex: 1;
    font-weight: 600;
  }
  .sz {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .rm {
    min-width: 22px;
    height: 22px;
  }
  .hrow {
    display: grid;
    grid-template-columns: 70px minmax(0, 1fr) 26px;
    align-items: center;
    gap: 8px;
    min-height: 26px;
    padding: 0 4px 0 8px;
    border-radius: 6px;
  }
  .hrow:nth-of-type(odd) {
    background: var(--zebra);
  }
  .hrow.hit {
    background: color-mix(in srgb, var(--success) 16%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--success) 50%, transparent);
  }
  .algo {
    color: var(--text-2);
    font-size: var(--fs-sm);
    font-weight: 500;
  }
  code {
    font-size: 11.5px;
    overflow-wrap: anywhere;
    user-select: text;
    line-height: 1.5;
    padding: 3px 0;
  }
  .copy {
    display: grid;
    place-items: center;
    width: 24px;
    height: 22px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-3);
  }
  .copy:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .err {
    color: var(--danger);
    font-size: var(--fs-sm);
  }
  .cmp {
    display: grid;
    gap: 0;
  }
  .cmp-field {
    display: grid;
    gap: 6px;
  }
  .cmp-field input {
    height: 30px;
    font-size: 12px;
  }
  .cmp-field.ok input {
    border-color: var(--success);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--success) 25%, transparent);
  }
  .cmp-field.no input {
    border-color: color-mix(in srgb, var(--danger) 60%, transparent);
  }
  .verdict {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-sm);
    font-weight: 500;
  }
  .verdict.ok {
    color: var(--success);
  }
  .verdict.no {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
