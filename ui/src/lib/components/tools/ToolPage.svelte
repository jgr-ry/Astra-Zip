<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import TitleBar from '../chrome/TitleBar.svelte';
  import { ui } from '../../stores/ui.svelte';

  let {
    title,
    text,
    icon,
    tint,
    children,
    wide = false,
  }: { title: string; text: string; icon: GlyphName; tint: string; children: Snippet; wide?: boolean } = $props();
</script>

<div class="page">
  <TitleBar leading={!ui.sidebar} bordered={false}>
    <div class="sp" data-tauri-drag-region></div>
  </TitleBar>
  <div class="scroll">
    <div class="inner" class:wide>
      <header>
        <span class="ico" style:--tint={tint}><Icon name={icon} size={26} stroke={1.6} /></span>
        <div>
          <h1>{title}</h1>
          <p>{text}</p>
        </div>
      </header>
      {@render children()}
    </div>
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-grouped);
    min-width: 0;
  }
  .sp {
    flex: 1;
    align-self: stretch;
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .inner {
    max-width: 640px;
    margin: 0 auto;
    padding: 0 28px 40px;
    display: grid;
    gap: 20px;
  }
  .inner.wide {
    max-width: 860px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .ico {
    flex: none;
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 14px;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 78%, white), var(--tint));
    box-shadow:
      inset 0 0.5px 0 rgba(255, 255, 255, 0.35),
      0 3px 10px color-mix(in srgb, var(--tint) 30%, transparent);
  }
  h1 {
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.025em;
  }
  header p {
    margin-top: 2px;
    color: var(--text-2);
    max-width: 62ch;
    line-height: 1.4;
  }
</style>
