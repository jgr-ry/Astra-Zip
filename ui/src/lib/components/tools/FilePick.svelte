<script lang="ts">
  import FileIcon from '../../icons/FileIcon.svelte';
  import { kindOfName } from '../../util/filetypes';
  import { extension, hostBasename, hostDirname } from '../../util/tree';
  import { t } from '../../i18n/index.svelte';

  let { path, label, onpick }: { path: string | null; label: string; onpick: () => void } = $props();
</script>

<div class="pick">
  {#if path}
    <FileIcon kind={kindOfName(hostBasename(path))} size={32} ext={extension(path)} />
    <div class="txt">
      <strong class="truncate" title={path}>{hostBasename(path)}</strong>
      <span class="truncate">{hostDirname(path)}</span>
    </div>
    <button type="button" class="btn" onclick={onpick}>{t('common.choose')}</button>
  {:else}
    <button type="button" class="empty" onclick={onpick}>
      <FileIcon kind="archive" size={32} ext="zip" />
      <span>{label}</span>
    </button>
  {/if}
</div>

<style>
  .pick {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding: 10px 12px;
    min-width: 0;
  }
  .txt {
    flex: 1;
    display: grid;
    min-width: 0;
  }
  .txt span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .empty {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    border: 0;
    background: transparent;
    color: var(--accent-text);
    font-weight: 550;
    text-align: left;
    padding: 0;
  }
  .empty:hover span {
    text-decoration: underline;
  }
</style>
