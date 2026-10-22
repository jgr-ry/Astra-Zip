<script lang="ts">
  import { tick } from 'svelte';
  import { scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../../icons/Icon.svelte';
  import { menu, type MenuEntry, type MenuItem } from '../../stores/menu.svelte';

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });
  let active = $state(-1);
  let sub = $state<{ index: number; x: number; y: number } | null>(null);

  const m = $derived(menu.current);
  const items = $derived(m?.items ?? []);
  const isItem = (e: MenuEntry): e is MenuItem => typeof e === 'object' && 'label' in e;

  $effect(() => {
    if (!m) return;
    active = -1;
    sub = null;
    pos = { x: m.x, y: m.y };
    void tick().then(() => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      let x = m.alignRight ? m.x - r.width : m.x;
      let y = m.y;
      if (x + r.width > innerWidth - 6) x = innerWidth - r.width - 6;
      if (y + r.height > innerHeight - 6) y = Math.max(6, m.y - r.height - (m.anchor ? 30 : 0));
      pos = { x: Math.max(6, x), y: Math.max(6, y) };
      el.focus();
    });
  });

  function run(item: MenuItem) {
    if (item.disabled || item.submenu) return;
    menu.close();
    item.action?.();
  }

  function enabledIndexes() {
    return items.map((e, i) => (isItem(e) && !e.disabled ? i : -1)).filter((i) => i >= 0);
  }

  function onkeydown(e: KeyboardEvent) {
    const idx = enabledIndexes();
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      menu.close();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!idx.length) return;
      const cur = idx.indexOf(active);
      active = e.key === 'ArrowDown' ? idx[(cur + 1) % idx.length] : idx[(cur - 1 + idx.length) % idx.length];
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      const it = items[active];
      if (it && isItem(it)) run(it);
    } else if (e.key === 'Tab') {
      e.preventDefault();
      menu.close();
    }
  }

  function openSub(i: number, target: HTMLElement) {
    const r = target.getBoundingClientRect();
    sub = { index: i, x: r.right - 4, y: r.top - 5 };
  }
</script>

<svelte:window
  onresize={() => menu.current && menu.close()}
  onblur={() => menu.current && menu.close()}
/>

{#if m}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="backdrop"
    onpointerdown={(e) => {
      e.preventDefault();
      menu.close();
    }}
    oncontextmenu={(e) => {
      e.preventDefault();
      menu.close();
    }}
  ></div>
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    bind:this={el}
    style:left="{pos.x}px"
    style:top="{pos.y}px"
    {onkeydown}
    transition:scale={{ start: 0.97, duration: 140, easing: cubicOut, opacity: 0 }}
  >
    {#each items as entry, i (i)}
      {#if entry === 'separator'}
        <div class="sep" role="separator"></div>
      {:else if 'heading' in entry}
        <div class="heading">{entry.heading}</div>
      {:else}
        <button
          type="button"
          role={entry.checked !== undefined ? 'menuitemcheckbox' : 'menuitem'}
          aria-checked={entry.checked}
          aria-disabled={entry.disabled}
          aria-haspopup={entry.submenu ? 'menu' : undefined}
          class="item"
          class:active={active === i}
          class:danger={entry.danger}
          class:disabled={entry.disabled}
          title={entry.hint}
          tabindex="-1"
          onpointerenter={(e) => {
            active = entry.disabled ? -1 : i;
            if (entry.submenu) openSub(i, e.currentTarget);
            else sub = null;
          }}
          onclick={() => run(entry)}
        >
          <span class="check">
            {#if entry.checked}<Icon name="check" size={13} stroke={2} />{/if}
          </span>
          {#if entry.icon}<span class="ic"><Icon name={entry.icon} size={15} /></span>{/if}
          <span class="lbl">{entry.label}</span>
          {#if entry.shortcut}<span class="sc">{entry.shortcut}</span>{/if}
          {#if entry.submenu}<span class="sc"><Icon name="chevronRight" size={12} stroke={1.8} /></span>{/if}
        </button>
      {/if}
    {/each}
  </div>
  {#if sub}
    {@const parent = items[sub.index]}
    {#if isItem(parent) && parent.submenu}
      <div class="menu submenu" role="menu" style:left="{sub.x}px" style:top="{sub.y}px">
        {#each parent.submenu as entry, j (j)}
          {#if entry === 'separator'}
            <div class="sep" role="separator"></div>
          {:else if 'heading' in entry}
            <div class="heading">{entry.heading}</div>
          {:else}
            <button type="button" role="menuitemradio" aria-checked={!!entry.checked} class="item" tabindex="-1" onclick={() => run(entry)}>
              <span class="check">{#if entry.checked}<Icon name="check" size={13} stroke={2} />{/if}</span>
              <span class="lbl">{entry.label}</span>
            </button>
          {/if}
        {/each}
      </div>
    {/if}
  {/if}
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 900;
  }
  .menu {
    position: fixed;
    z-index: 901;
    min-width: 210px;
    max-width: 320px;
    padding: 5px;
    border-radius: 10px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-pop);
    transform-origin: top left;
    outline: none;
  }
  .submenu {
    min-width: 170px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 24px;
    padding: 0 10px 0 4px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
    text-align: left;
  }
  .item.active {
    background: var(--accent);
    color: var(--on-accent);
  }
  .item.danger:not(.active) {
    color: var(--danger);
  }
  .item.disabled {
    color: var(--text-3);
  }
  .check {
    width: 14px;
    display: grid;
    place-items: center;
    flex: none;
  }
  .ic {
    display: grid;
    place-items: center;
    opacity: 0.85;
    margin-right: 2px;
  }
  .lbl {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc {
    color: var(--text-3);
    font-size: var(--fs-sm);
    padding-left: 16px;
  }
  .item.active .sc {
    color: inherit;
    opacity: 0.8;
  }
  .sep {
    height: 1px;
    margin: 5px 10px;
    background: var(--sep);
  }
  .heading {
    padding: 4px 10px 2px 24px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--text-2);
  }
</style>
