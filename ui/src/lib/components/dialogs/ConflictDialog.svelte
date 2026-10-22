<script lang="ts">
  import Dialog from './Dialog.svelte';
  import FileIcon from '../../icons/FileIcon.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import { jobs, type Job } from '../../stores/jobs.svelte';
  import { i18n, t } from '../../i18n/index.svelte';
  import { kindOfName } from '../../util/filetypes';
  import { extension, hostBasename } from '../../util/tree';
  import type { ConflictChoice } from '../../api';

  let { job }: { job: Job } = $props();
  const c = $derived(job.conflict!);
  const name = $derived(hostBasename(c.path));
  const kind = $derived(kindOfName(name));
  let applyAll = $state(false);

  function answer(choice: ConflictChoice) {
    void jobs.answer(job.id, choice, applyAll);
  }

  const newerIncoming = $derived((c.newModified ?? 0) > (c.existingModified ?? 0));
  const largerIncoming = $derived(c.newSize > c.existingSize);
</script>

<Dialog label={t('conflict.title', { name })} width={520} onclose={() => answer('cancel')}>
  <h2>{t('conflict.title', { name })}</h2>
  <p class="text">{t('conflict.text')}</p>

  <div class="compare">
    <div class="side">
      <span class="caption">{t('conflict.existing')}</span>
      <FileIcon {kind} size={44} ext={extension(name)} />
      <strong class="tnum">{i18n.size(c.existingSize)}</strong>
      <span class="date">{i18n.date(c.existingModified)}</span>
      <span class="tags">
        {#if !newerIncoming}<span class="tag">{t('conflict.newer')}</span>{/if}
        {#if !largerIncoming && c.existingSize !== c.newSize}<span class="tag">{t('conflict.larger')}</span>{/if}
      </span>
    </div>
    <div class="vs" aria-hidden="true">
      <svg width="22" height="22" viewBox="0 0 20 20"><path d="M4 7.5h11l-3-3M16 12.5H5l3 3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
    </div>
    <div class="side incoming">
      <span class="caption">{t('conflict.incoming')}</span>
      <FileIcon {kind} size={44} ext={extension(name)} />
      <strong class="tnum">{i18n.size(c.newSize)}</strong>
      <span class="date">{i18n.date(c.newModified)}</span>
      <span class="tags">
        {#if newerIncoming}<span class="tag accent">{t('conflict.newer')}</span>{/if}
        {#if largerIncoming}<span class="tag accent">{t('conflict.larger')}</span>{/if}
      </span>
    </div>
  </div>
  <p class="path truncate" title={c.path}>{c.path}</p>

  <div class="foot">
    <Checkbox bind:checked={applyAll}>{t('conflict.applyAll')}</Checkbox>
  </div>
  <div class="buttons">
    <button type="button" class="btn lg" onclick={() => answer('cancel')}>{t('conflict.cancel')}</button>
    <span class="sp"></span>
    <button type="button" class="btn lg" onclick={() => answer('skip')}>{t('conflict.skip')}</button>
    <button type="button" class="btn lg" onclick={() => answer('rename')}>{t('conflict.keepBoth')}</button>
    <button type="button" class="btn lg primary" onclick={() => answer('replace')} data-autofocus>{t('conflict.replace')}</button>
  </div>
</Dialog>

<style>
  h2 {
    font-size: var(--fs-md);
    font-weight: 700;
    word-break: break-word;
  }
  .text {
    margin-top: 4px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .compare {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
  }
  .side {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 12px 8px;
    border-radius: 10px;
    background: var(--fill);
  }
  .side.incoming {
    background: var(--accent-tint);
  }
  .side .caption {
    margin-bottom: 4px;
  }
  .side strong {
    margin-top: 4px;
    font-size: var(--fs);
  }
  .date {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .tags {
    display: flex;
    gap: 4px;
    min-height: 18px;
    margin-top: 2px;
  }
  .tag {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--fill-2);
    font-size: var(--fs-xs);
    font-weight: 600;
    color: var(--text-2);
  }
  .tag.accent {
    background: var(--accent);
    color: var(--on-accent);
  }
  .vs {
    color: var(--text-3);
  }
  .path {
    margin-top: 10px;
    font-size: var(--fs-xs);
    color: var(--text-3);
  }
  .foot {
    margin-top: 14px;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 14px;
  }
  .buttons .btn {
    padding: 0 14px;
  }
  .sp {
    flex: 1;
  }
</style>
