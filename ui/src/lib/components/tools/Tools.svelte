<script lang="ts">
  import { ui } from '../../stores/ui.svelte';
  import RepairTool from './RepairTool.svelte';
  import ConvertTool from './ConvertTool.svelte';
  import TestTool from './TestTool.svelte';
  import ChecksumsTool from './ChecksumsTool.svelte';
  import SplitTool from './SplitTool.svelte';
  import BenchmarkTool from './BenchmarkTool.svelte';
  import FindTool from './FindTool.svelte';
</script>

{#key ui.tool}
  {#if ui.tool === 'find'}
    <FindTool />
  {:else if ui.tool === 'repair'}
    <RepairTool />
  {:else if ui.tool === 'convert'}
    <ConvertTool />
  {:else if ui.tool === 'test'}
    <TestTool />
  {:else if ui.tool === 'checksums'}
    <ChecksumsTool />
  {:else if ui.tool === 'split'}
    <SplitTool />
  {:else}
    <BenchmarkTool />
  {/if}
{/key}
