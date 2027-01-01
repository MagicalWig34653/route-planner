<script lang="ts">
  // All routes, or the ones in a folder. Beside the routes on wide screens, in a panel on phones.
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import type { Shelf } from './kept.svelte';

  interface Props { shelf: Shelf; chosen: number | null; onchoose: (folder: number | null) => void; oncreate: () => void; /** tours of groups that are listed with all routes */ tours?: number }
  let { shelf, chosen, onchoose, oncreate, tours = 0 }: Props = $props();
  const held = (folder: number) => shelf.routes.filter((route) => route.folder_id === folder).length;
</script>

{#snippet entry(id: number | null, name: string, count: number)}
  <li>
    <button type="button" aria-current={chosen === id ? 'true' : undefined} onclick={() => onchoose(id)}>
      <Icon name={id === null ? 'list' : 'folder'} /><span>{name}</span><small>{count}<span class="visually-hidden">{count === 1 ? ' Route' : ' Routen'}</span></small>
    </button>
  </li>
{/snippet}

<ul>
  {@render entry(null, 'Alle Routen', shelf.routes.length + tours)}
  {#each shelf.folders as folder (folder.id)}{@render entry(folder.id, folder.name, held(folder.id))}{/each}
</ul>
<Button look="plain" icon="plus" onclick={oncreate}>Neuer Ordner</Button>

<style>
  ul { display: grid; gap: 0.15rem; }
  button { width: 100%; min-height: var(--tap); padding: 0.3rem 0.9rem; border: 0; border-radius: var(--radius-pill); background: none; display: flex; align-items: center; gap: 0.7rem; text-align: left; font-weight: 700; cursor: pointer; }
  button > span { flex: 1; overflow-wrap: anywhere; }
  small { font-variant-numeric: tabular-nums; }
  [aria-current] { background: var(--selected); color: var(--on-selected); }
  @media (hover: hover) { button:not([aria-current]):hover { background: var(--fill); } }
</style>
