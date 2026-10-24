<script lang="ts">
  import Sheet from './Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import { ui, type ExtractSheetState } from '../../stores/ui.svelte';
  import { archive } from '../../stores/archive.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { i18n, t, type MessageKey } from '../../i18n/index.svelte';
  import { api, type Overwrite, type SpaceCheck } from '../../api';
  import { defaultDest, destinations, extract } from '../../stores/actions';
  import { extension, hostBasename, hostJoin, stripArchiveExt } from '../../util/tree';

  let { state: st }: { state: ExtractSheetState } = $props();

  const a = $derived(archive.opened!);
  const name = $derived(hostBasename(a.info.path));
  const d = destinations();

  let dest = $state(defaultDest());
  let createFolder = $state(true);
  // svelte-ignore state_referenced_locally
  let what = $state<'all' | 'sel'>(st.whatSelection && st.selection.length ? 'sel' : 'all');
  let overwrite = $state<Overwrite>(settings.value.overwrite);
  let flatten = $state(false);
  let openAfter = $state(settings.value.afterExtract === 'openFolder');
  let deleteAfter = $state(false);
  let busy = $state(false);
  const canDelete = $derived(what === 'all' && !archive.parents.length);

  // Room on the destination's disk, and whether the archive can be used up
  // while extracting (no room needed for both).
  let space = $state<SpaceCheck | null>(null);
  let saveSpace = $state(false);
  let verifyFirst = $state(false);
  const short = $derived(!!space && space.free !== null && space.needed > space.free);
  const canSave = $derived(!!space?.saveSpace && !archive.parents.length);
  $effect(() => {
    const target = dest.trim();
    const sel = what === 'sel' ? st.selection : [];
    const flat = flatten;
    if (!target) return;
    const id = a.id;
    const timer = setTimeout(async () => {
      try {
        const r = await api.spaceCheck(id, { dest: target, selection: sel, base: null, flatten: flat, overwrite: 'replace', keepBroken: false, threads: 0 });
        space = r;
      } catch {
        space = null;
      }
    }, 250);
    return () => clearTimeout(timer);
  });
  const reason = $derived(space?.saveSpaceReason ? (`extract.saveSpaceWhy.${space.saveSpaceReason}` as MessageKey) : null);

  // predicted final folder (the engine decides with smartDestination; this is only a preview)
  const singleTop = $derived((archive.tree?.root.children.length ?? 0) === 1 && archive.tree?.root.children[0].isDir);
  const preview = $derived(createFolder && !singleTop ? hostJoin(dest, stripArchiveExt(name)) : dest);

  const quick = $derived(
    [
      { id: 'next', label: t('extract.nextToArchive'), path: d.next, icon: 'archive' as const },
      { id: 'desktop', label: t('extract.desktop'), path: d.desktop, icon: 'home' as const },
      { id: 'downloads', label: t('extract.downloads'), path: d.downloads, icon: 'arrowDownCircle' as const },
    ].filter((q) => q.path),
  );

  async function choose() {
    const r = await api.pickOpen({ title: t('dialogs.chooseDest'), directory: true, defaultPath: dest });
    if (r?.[0]) dest = r[0];
  }

  async function submit() {
    if (busy || !dest.trim()) return;
    busy = true;
    const req = {
      dest: dest.trim(),
      createFolder,
      selection: what === 'sel' ? st.selection : [],
      flatten,
      overwrite,
      openAfter,
      deleteAfter: canDelete && deleteAfter && !(canSave && saveSpace),
      saveSpace: canSave && saveSpace,
      verifyFirst: canSave && saveSpace && verifyFirst,
    };
    ui.sheet = null;
    await extract(req);
  }
</script>

<Sheet title={t('extract.title', { name })} subtitle={a.info.path} width={560} onclose={() => (ui.sheet = null)}>
  {#snippet icon()}<FileIcon kind="archive" size={40} ext={extension(name)} />{/snippet}

  <form
    class="form"
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <div class="grp">
      <label class="lbl" for="x-dest">{t('extract.destination')}</label>
      <div class="dest">
        <input id="x-dest" class="field mono-ish" bind:value={dest} spellcheck="false" />
        <button type="button" class="btn" onclick={choose}>{t('common.choose')}</button>
      </div>
      <div class="quick" role="group" aria-label={t('extract.destination')}>
        {#each quick as q (q.id)}
          <button type="button" class="chip" class:on={dest === q.path} onclick={() => (dest = q.path!)} title={q.path}>
            <Icon name={q.icon} size={14} />{q.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="group">
      <div class="row">
        <span class="label">
          {t('extract.createFolder')}
          <small>{t('extract.createFolderHint')}</small>
        </span>
        <Toggle bind:checked={createFolder} label={t('extract.createFolder')} />
      </div>
      <div class="row result">
        <span class="label"><small>{t('extract.willExtractTo')}</small><span class="path truncate" title={preview}>{preview}</span></span>
      </div>
    </div>

    <div class="grp">
      <span class="lbl">{t('extract.what')}</span>
      <Segmented
        label={t('extract.what')}
        bind:value={what}
        options={[
          { value: 'all', label: t('extract.all') },
          { value: 'sel', label: t('extract.selection', { count: st.selection.length }), disabled: !st.selection.length },
        ]}
      />
    </div>

    <div class="grp">
      <span class="lbl">{t('extract.overwrite')}</span>
      <Segmented
        label={t('extract.overwrite')}
        stretch
        bind:value={overwrite}
        options={[
          { value: 'ask', label: t('overwrite.ask') },
          { value: 'replace', label: t('overwrite.replace') },
          { value: 'skip', label: t('overwrite.skip') },
          { value: 'rename', label: t('overwrite.rename') },
          { value: 'newer', label: t('overwrite.newer') },
        ]}
      />
    </div>

    <div class="group">
      <div class="row">
        <span class="label">{t('extract.flatten')}<small>{t('extract.flattenHint')}</small></span>
        <Toggle bind:checked={flatten} label={t('extract.flatten')} />
      </div>
      <div class="row">
        <span class="label">{t('extract.openAfter')}</span>
        <Toggle bind:checked={openAfter} label={t('extract.openAfter')} />
      </div>
      {#if space}
        <div class="row space" class:short>
          <span class="label">
            <span class="tnum">{t('extract.spaceNeeded', { size: i18n.size(space.needed) })}</span>
            {#if space.free !== null}
              <small class:warn-text={short}>
                {#if short}<Icon name="warning" size={12} />{t('extract.spaceShort', { size: i18n.size(space.needed - space.free) })}{:else}{t('extract.spaceFree', { size: i18n.size(space.free) })}{/if}
              </small>
            {/if}
          </span>
        </div>
        {#if space.tooLarge}
          <div class="row warn">
            <span class="label"><small class="warn-text"><Icon name="warning" size={12} />{t('extract.tooLargeFat32', { name: space.tooLarge })}</small></span>
          </div>
        {/if}
        {#if !archive.parents.length && (canSave || what === 'all')}
          <div class="row" class:on={canSave && saveSpace} class:offer={canSave && !saveSpace && short}>
            <span class="label">
              {t('extract.saveSpace')}
              <small>
                {#if canSave}
                  {#if short && !saveSpace}<strong>{t('extract.saveSpaceOffer')}</strong><br />{/if}
                  {t('extract.saveSpaceHint')}
                  {#if saveSpace && space.saveSpace}<br />{t('extract.saveSpacePeak', { size: i18n.size(space.saveSpace.peak) })}{/if}
                {:else if reason}
                  {t(reason)}
                {/if}
              </small>
            </span>
            <Toggle checked={canSave && saveSpace} disabled={!canSave} label={t('extract.saveSpace')} onchange={(v: boolean) => (saveSpace = v)} />
          </div>
          {#if canSave && saveSpace}
            <div class="row warn">
              <span class="label"><small class="warn-text"><Icon name="warning" size={12} />{t('extract.saveSpaceWarn')}</small></span>
            </div>
            <div class="row">
              <span class="label">{t('extract.verifyFirst')}<small>{t('extract.verifyFirstHint')}</small></span>
              <Toggle bind:checked={verifyFirst} label={t('extract.verifyFirst')} />
            </div>
          {/if}
        {/if}
      {/if}
      {#if canDelete && !(canSave && saveSpace)}
        <div class="row" class:warn={deleteAfter}>
          <span class="label">
            {t('extract.deleteAfter')}
            <small class:warn-text={deleteAfter}>
              {#if deleteAfter}<Icon name="warning" size={12} />{/if}{t('extract.deleteAfterHint')}
            </small>
          </span>
          <Toggle bind:checked={deleteAfter} label={t('extract.deleteAfter')} />
        </div>
      {/if}
    </div>
  </form>

  {#snippet footer()}
    <span class="spacer"></span>
    <button type="button" class="btn lg" onclick={() => (ui.sheet = null)}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" disabled={busy || !dest.trim()} onclick={submit}>
      <Icon name="extract" size={15} stroke={1.8} />{t('extract.submit')}
    </button>
  {/snippet}
</Sheet>

<style>
  .form {
    display: grid;
    gap: 16px;
  }
  .grp {
    display: grid;
    gap: 7px;
  }
  .lbl {
    font-weight: 600;
    font-size: var(--fs);
  }
  .dest {
    display: flex;
    gap: 8px;
  }
  .dest input {
    flex: 1;
  }
  .quick {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 10px 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--fill);
    color: var(--text-2);
    font-size: var(--fs-sm);
    transition: background var(--dur-1);
  }
  .chip:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .chip.on {
    background: var(--accent-tint);
    color: var(--accent-text);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .result .label {
    display: grid;
    gap: 1px;
  }
  .result small {
    margin: 0;
  }
  .path {
    font-size: var(--fs-sm);
    color: var(--text);
  }
  .spacer {
    flex: 1;
  }
  .row.warn {
    background: color-mix(in srgb, var(--orange) 8%, transparent);
  }
  .row.offer {
    background: color-mix(in srgb, var(--accent) 5%, transparent);
  }
  .row.on {
    background: color-mix(in srgb, var(--accent) 7%, transparent);
  }
  .space .label {
    display: grid;
    gap: 1px;
  }
  .space.short {
    background: color-mix(in srgb, var(--orange) 8%, transparent);
  }
  .warn-text {
    display: flex !important;
    align-items: center;
    gap: 4px;
    color: var(--warning-text) !important;
  }
</style>
