<script lang="ts">
  // One of the saved routes, for a workout.
  import { length, metres } from '../planner/words';
  import { loadShelf, type Route, type Shelf } from '../routes/kept.svelte';
  import RoutePicture from '../routes/RoutePicture.svelte';
  import Icon from '../ui/Icon.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';

  let { disabled, onpick }: { disabled: boolean; onpick: (route: Route) => void } = $props();
  let wanted = $state('');
  const matching = ({ routes }: Shelf) => {
    const words = wanted.trim().toLocaleLowerCase('de');
    return routes.filter((route) => [route.name, ...route.places].some((text) => text.toLocaleLowerCase('de').includes(words)));
  };
</script>

<Loaded load={loadShelf}>
  {#snippet children(shelf: Shelf)}
    {const routes = $derived(matching(shelf))}
    {#if !shelf.routes.length}
      <Note icon="route" title="Noch keine Route gesichert">Plane eine Strecke auf der Karte und tippe dort auf „Sichern“. Dann kannst du sie hier wählen.</Note>
    {:else}
      {#if shelf.routes.length > 5}<label><Icon name="search" /><input type="search" placeholder="Route oder Ort" aria-label="Route oder Ort suchen" bind:value={wanted} /></label>{/if}
      <ul aria-label="Routen">
        {#each routes as route (route.id)}
          <li><button type="button" {disabled} onclick={() => onpick(route)}>
            <span class="picture"><RoutePicture {route} /></span>
            <span class="text"><b>{route.name}</b><small class="soft">{length(route.length_m)}{route.climb_m === null ? '' : `, ${metres(route.climb_m)} bergauf`}</small></span>
          </button></li>
        {:else}<li><Note icon="search" title="Nichts gefunden">Keine Route heißt so oder führt durch diesen Ort.</Note></li>{/each}
      </ul>
    {/if}
  {/snippet}
</Loaded>

<style>
  label { display: flex; align-items: center; gap: 0.6rem; min-height: 3rem; padding: 0 1rem; border-radius: var(--radius-pill); background: var(--fill); }
  label:focus-within { outline: 3px solid var(--focus); outline-offset: 2px; }
  input { flex: 1; min-height: 3rem; border: 0; background: none; outline: none; }
  li:not(:last-child) { border-bottom: 1px solid var(--line); }
  button { width: 100%; display: flex; align-items: center; gap: 0.9rem; padding: 0.5rem 0; border: 0; background: none; text-align: left; cursor: pointer; border-radius: 0.8rem; }
  button:active { background: var(--fill); }
  @media (hover: hover) { button:hover { background: var(--fill); } }
  .picture { flex: 0 0 5.5rem; }
  .text { overflow-wrap: anywhere; }
  small { display: block; }
</style>
