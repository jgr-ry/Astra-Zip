<script lang="ts">
  import { GLYPHS, type GlyphName } from './glyphs';

  let {
    name,
    size = 18,
    stroke = 1.5,
    label,
    class: cls = '',
  }: { name: GlyphName; size?: number; stroke?: number; label?: string; class?: string } = $props();
</script>

<svg
  class="glyph {cls}"
  width={size}
  height={size}
  viewBox="0 0 20 20"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {@html GLYPHS[name]}
</svg>

<style>
  .glyph {
    flex: none;
    display: block;
  }
  .glyph :global(.f) {
    fill: currentColor;
    stroke: none;
  }
</style>
