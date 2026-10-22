<script lang="ts">
  import type { FileKind } from '../util/filetypes';

  import { archiveIconIdFromExt, archiveIconUrl } from './archiveIcons';

  let {
    kind,
    size = 18,
    ext = '',
    locked = false,
    sfx = false,
  }: { kind: FileKind; size?: number; ext?: string; locked?: boolean; sfx?: boolean } = $props();

  const archiveId = $derived(kind === 'archive' || (sfx && ext === 'exe') ? archiveIconIdFromExt(ext, { sfx }) : null);

  const uid = $props.id();
  const big = $derived(size >= 40);
  const label = $derived(ext.replace(/^tar\./, '').toUpperCase().slice(0, 4));

  // Tint per kind — in the spirit of macOS document icons, our own colours.
  const TINT: Record<FileKind, string> = {
    folder: '#4aa3f5',
    doc: '#2f6fe4',
    image: '#2eb67d',
    video: '#7a4dde',
    audio: '#f2416b',
    code: '#5b5bd6',
    text: '#8a8f99',
    pdf: '#e2403a',
    archive: '#6a4cf0',
    exe: '#4b5563',
    font: '#2b2b30',
    sheet: '#20a456',
    slides: '#f07a1a',
  };
  const tint = $derived(TINT[kind]);
</script>

{#if archiveId}
  <span class="arc-icon" style:width="{size}px" style:height="{size}px" aria-hidden="true">
    <img src={archiveIconUrl(archiveId, size)} alt="" width={size} height={size} draggable="false" />
    {#if locked}
      <svg class="lock-badge" viewBox="0 0 20 20" width={Math.max(9, size * 0.38)} height={Math.max(9, size * 0.38)}>
        <circle cx="10" cy="10" r="10" fill="#ffffff" stroke="rgba(0,0,0,.18)" stroke-width="1" />
        <path d="M6.4 9.3V7.8a3.6 3.6 0 0 1 7.2 0v1.5h.3a1.6 1.6 0 0 1 1.6 1.6v4.3a1.6 1.6 0 0 1-1.6 1.6H6.1a1.6 1.6 0 0 1-1.6-1.6v-4.3a1.6 1.6 0 0 1 1.6-1.6Zm2.1 0h3V7.8a1.5 1.5 0 0 0-3 0Z" fill="#e6a100" />
      </svg>
    {/if}
  </span>
{:else}
<svg
  class="file-icon"
  width={size}
  height={size}
  viewBox="0 0 64 64"
  aria-hidden="true"
  style:--tint={tint}
>
  <defs>
    <linearGradient id="pg{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" />
      <stop offset="1" stop-color="#f1f2f5" />
    </linearGradient>
    <linearGradient id="fb{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#7cc2fb" />
      <stop offset="1" stop-color="#4aa3f5" />
    </linearGradient>
    <linearGradient id="ft{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#5fb0f6" />
      <stop offset="1" stop-color="#3a8ee6" />
    </linearGradient>
    <linearGradient id="sky{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#7cc8ff" />
      <stop offset="1" stop-color="#bfe6ff" />
    </linearGradient>
    <linearGradient id="vid{uid}" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#9a6bff" />
      <stop offset="1" stop-color="#5a32c9" />
    </linearGradient>
    <linearGradient id="arc{uid}" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#8a74ff" />
      <stop offset="1" stop-color="#4b33d6" />
    </linearGradient>
    <linearGradient id="exe{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#6b7280" />
      <stop offset="1" stop-color="#374151" />
    </linearGradient>
  </defs>

  {#if kind === 'folder'}
    <!-- back -->
    <path d="M6 15.5a4 4 0 0 1 4-4h12.6a4 4 0 0 1 2.9 1.2l2.3 2.4a4 4 0 0 0 2.9 1.2H54a4 4 0 0 1 4 4V22H6Z" fill="url(#ft{uid})" />
    <!-- front -->
    <path d="M6 21.5a3 3 0 0 1 3-3h46a3 3 0 0 1 3 3V50a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4Z" fill="url(#fb{uid})" />
    <path d="M6 21.5a3 3 0 0 1 3-3h46a3 3 0 0 1 3 3v.8H6Z" fill="#ffffff" opacity=".45" />
    <path d="M6 50a4 4 0 0 0 4 4h44a4 4 0 0 0 4-4" fill="none" stroke="#2f7fd3" stroke-opacity=".35" stroke-width="1" />
  {:else if kind === 'exe'}
    <rect x="9" y="11" width="46" height="42" rx="9" fill="url(#exe{uid})" />
    <rect x="9" y="11" width="46" height="42" rx="9" fill="none" stroke="#000" stroke-opacity=".18" />
    <rect x="17" y="21" width="30" height="22" rx="3.5" fill="none" stroke="#fff" stroke-width="2.6" />
    <path d="M17 27h30" stroke="#fff" stroke-width="2.6" />
    <path d="M24 33.5l3 2.5-3 2.5M30 38.5h6" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" />
  {:else}
    <!-- page -->
    <path
      d="M14 5h24.5L52 18.5V55a4 4 0 0 1-4 4H14a4 4 0 0 1-4-4V9a4 4 0 0 1 4-4Z"
      fill="url(#pg{uid})"
      stroke="rgba(0,0,0,.2)"
      stroke-width="1"
    />
    <path d="M38.5 5v9.5a4 4 0 0 0 4 4H52" fill="#e3e5ea" stroke="rgba(0,0,0,.2)" stroke-width="1" stroke-linejoin="round" />

    {#if kind === 'image'}
      <g transform="translate(0 {big ? -3 : 0})">
        <rect x="16" y="24" width="30" height="22" rx="3" fill="url(#sky{uid})" />
        <circle cx="38.5" cy="30" r="3" fill="#ffd34d" />
        <path d="M16 41l8-8 6 6 4-3.5 12 9.5V43a3 3 0 0 1-3 3H19a3 3 0 0 1-3-3Z" fill="#2eb67d" />
        <path d="M16 43l8-6 7 5 3-2 12 6" fill="none" stroke="#1f8f5f" stroke-width="1" opacity=".5" />
      </g>
    {:else if kind === 'video'}
      <g transform="translate(0 {big ? -3 : 0})">
        <rect x="16" y="24" width="30" height="22" rx="4" fill="url(#vid{uid})" />
        <path d="M28 29.5v11l9-5.5Z" fill="#fff" />
      </g>
    {:else if kind === 'audio'}
      <g transform="translate(0 {big ? -3 : 0})" fill="var(--tint)">
        <path d="M27 25.5l13-3v15" fill="none" stroke="var(--tint)" stroke-width="3" stroke-linejoin="round" />
        <path d="M27 25.5V41" fill="none" stroke="var(--tint)" stroke-width="3" />
        <ellipse cx="23.6" cy="42" rx="4.6" ry="3.7" />
        <ellipse cx="36.6" cy="38.5" rx="4.6" ry="3.7" />
      </g>
    {:else if kind === 'code'}
      <g transform="translate(0 {big ? -3 : 0})" fill="none" stroke="var(--tint)" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round">
        <path d="M24 28l-7 7 7 7M38 28l7 7-7 7" />
        <path d="M33.5 25.5l-5 19" stroke-width="2.8" opacity=".75" />
      </g>
    {:else if kind === 'text' || kind === 'doc'}
      <g stroke={kind === 'doc' ? 'var(--tint)' : '#a3a8b2'} stroke-width="2.4" stroke-linecap="round" opacity={kind === 'doc' ? 0.9 : 1}>
        <path d="M17 24h18M17 29.5h27M17 35h27M17 40.5h22" />
        {#if !big}<path d="M17 46h25" />{/if}
      </g>
    {:else if kind === 'pdf'}
      <g transform="translate(0 {big ? -4 : 0})">
        <path
          d="M31 22c-2.4 0-2.2 4.2.6 9.4 2.8 5.3 6.6 8.8 10 8.8 2.6 0 2.3-2.7-1-2.9-4.3-.3-11.8 1.9-16.4 5.2-3 2.2-1.6 4.5.6 3 3-2 6.8-10.3 7.7-16.5.5-3.7.6-7-1.5-7Z"
          fill="none"
          stroke="var(--tint)"
          stroke-width="2.4"
          stroke-linejoin="round"
        />
      </g>
    {:else if kind === 'archive' && size < 28}
      <rect x="24" y="5.5" width="14" height="53" fill="url(#arc{uid})" />
      {#each [0, 1, 2, 3, 4] as i (i)}
        <rect x={i % 2 ? 31 : 26} y={9 + i * 6} width="5" height="3.4" rx="1" fill="#fff" />
      {/each}
      <rect x="25.5" y="40" width="11" height="12" rx="2.5" fill="#fff" />
      <rect x="28.5" y="43" width="5" height="6" rx="1.5" fill="url(#arc{uid})" />
    {:else if kind === 'archive'}
      <g transform="translate(0 {big ? -3 : 0})">
        <rect x="27" y="5.5" width="8" height="34" fill="url(#arc{uid})" opacity=".14" />
        {#each [0, 1, 2, 3, 4, 5] as i (i)}
          <rect x={i % 2 ? 31 : 27} y={8 + i * 4.6} width="4.4" height="3" rx="1" fill="url(#arc{uid})" />
        {/each}
        <path d="M26 36.5h10.4a1.5 1.5 0 0 1 1.5 1.7l-1 8.2a4 4 0 0 1-4 3.5h-3.4a4 4 0 0 1-4-3.5l-1-8.2a1.5 1.5 0 0 1 1.5-1.7Z" fill="url(#arc{uid})" />
        <circle cx="31.2" cy="45.4" r="1.6" fill="#fff" />
      </g>
    {:else if kind === 'font'}
      <text x="31" y={big ? 40 : 44} text-anchor="middle" font-family="Georgia, 'Times New Roman', serif" font-size="22" font-weight="700" fill="var(--tint)">Aa</text>
    {:else if kind === 'sheet'}
      <g transform="translate(0 {big ? -3 : 0})">
        <rect x="16" y="23" width="30" height="23" rx="3" fill="#ffffff" stroke="var(--tint)" stroke-width="2" />
        <path d="M16 30.6h30M16 38.3h30M26 23v23M36 23v23" stroke="var(--tint)" stroke-width="1.6" />
        <rect x="16" y="23" width="30" height="7.6" rx="3" fill="var(--tint)" opacity=".85" />
      </g>
    {:else if kind === 'slides'}
      <g transform="translate(0 {big ? -3 : 0})">
        <rect x="15" y="24" width="32" height="21" rx="3" fill="var(--tint)" />
        <rect x="19.5" y="35" width="4" height="6" rx="1" fill="#fff" />
        <rect x="26" y="31" width="4" height="10" rx="1" fill="#fff" />
        <rect x="32.5" y="28" width="4" height="13" rx="1" fill="#fff" />
        <rect x="39" y="33" width="4" height="8" rx="1" fill="#fff" opacity=".8" />
      </g>
    {/if}

    {#if big && label && kind !== 'text' && kind !== 'doc' && kind !== 'font'}
      <text
        x="31"
        y="54"
        text-anchor="middle"
        font-family="'Inter Variable', system-ui, sans-serif"
        font-size="7.6"
        font-weight="700"
        letter-spacing=".4"
        fill="var(--tint)">{label}</text
      >
    {/if}
  {/if}

  {#if locked}
    <g transform="translate(40 38)">
      <circle cx="10" cy="10" r="10" fill="#ffffff" stroke="rgba(0,0,0,.18)" stroke-width="1" />
      <path
        d="M6.4 9.3V7.8a3.6 3.6 0 0 1 7.2 0v1.5h.3a1.6 1.6 0 0 1 1.6 1.6v4.3a1.6 1.6 0 0 1-1.6 1.6H6.1a1.6 1.6 0 0 1-1.6-1.6v-4.3a1.6 1.6 0 0 1 1.6-1.6Zm2.1 0h3V7.8a1.5 1.5 0 0 0-3 0Z"
        fill="#e6a100"
      />
    </g>
  {/if}
</svg>
{/if}

<style>
  .arc-icon {
    position: relative;
    flex: none;
    display: block;
  }
  .arc-icon img {
    display: block;
    width: 100%;
    height: 100%;
    -webkit-user-drag: none;
  }
  .lock-badge {
    position: absolute;
    right: -2%;
    bottom: 2%;
  }
  .file-icon {
    flex: none;
    display: block;
    overflow: visible;
  }
</style>
