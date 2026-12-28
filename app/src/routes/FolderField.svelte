<script lang="ts">
  // Which folder a route goes into.
  import Icon from '../ui/Icon.svelte';
  import type { Folder } from './kept.svelte';

  /** required: there has to be a folder, for putting something into one. */
  let { folders, value = $bindable(), required = false }: { folders: Folder[]; value: number | null; required?: boolean } = $props();
  const id = $props.id();
</script>

{#if folders.length}
  <div>
    <label for={id}>Ordner</label>
    <span><select {id} bind:value>
      {#if !required}<option value={null}>Ohne Ordner</option>{/if}
      {#each folders as folder (folder.id)}<option value={folder.id}>{folder.name}</option>{/each}
    </select><Icon name="chevron" /></span>
  </div>
{/if}

<style>
  div { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  span { position: relative; }
  span > :global(svg) { position: absolute; right: 0.9rem; top: 50%; translate: 0 -50%; rotate: 90deg; pointer-events: none; }
  select { appearance: none; min-height: 3rem; width: 100%; padding: 0.5rem 2.8rem 0.5rem 0.9rem; border: 0; border-radius: 0.9rem; background: var(--fill); }
</style>
