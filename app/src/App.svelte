<script lang="ts">
  import Confirm from './account/Confirm.svelte';
  import { confirmation } from './account/confirmation.svelte';
  import Moved from './account/Moved.svelte';
  import { loadSession, session } from './account/session.svelte';
  import { loadManifest } from './data/manifest';
  import { allItems } from './offline/store';
  import BikeMap from './map/BikeMap.svelte';
  import Planner from './planner/ui/Planner.svelte';
  import MapSheet from './map/MapSheet.svelte';
  import { settings } from './settings.svelte';
  import type { Map as MapLibre } from 'maplibre-gl';
  import { MediaQuery } from 'svelte/reactivity';
  import Button from './ui/Button.svelte';
  import { location, navigate, viewFor } from './ui/views.svelte';

  let loading: ReturnType<typeof loadManifest> | undefined = $state.raw();
  let choosingMap = $state(false);
  /** Rides joined on this device, to find them again without an account. */
  let hasRides = $state(false);
  $effect(() => { if (location.path === '/') void allItems().then((items) => (hasRides = items.some(({ key }) => key.startsWith('ride:')))); });
  /** Beside the panel is room for words on the button to the account. */
  const roomy = new MediaQuery('min-width: 1100px');
  let map: MapLibre | undefined = $state.raw();
  const view = $derived(viewFor(location.path));
  // The map loads when it is first shown and stays from then on: whoever opens an account page does not wait for it.
  $effect(() => { if (!view) loading ??= loadManifest(); });

  // Without a connection the map still works; pages that need the account say so themselves.
  if (session.me === undefined) loadSession().catch(() => {});
</script>

{#snippet routesText()}Deine Routen{/snippet}
{#snippet signInText()}Anmelden{/snippet}

<main class={{ covered: view }}>
  <h1 class="visually-hidden">Routenplaner</h1>
  {#if loading}{#await loading}
    <div class="shape">
      <span class="visually-hidden" role="status">Karte wird geladen …</span>
      <i class="search"></i>
      <div class="panel"><i class="waiting"></i><i class="waiting"></i></div>
    </div>
  {:then manifest}
    <BikeMap {manifest} kind={settings.map} onready={(ready) => (map = ready)} />
    {#if map}
      <Planner {map} {manifest} onmaps={() => (choosingMap = true)}>
        {#if hasRides}<Button look="floating" icon="train" label="Deine Ausfahrten" onclick={() => navigate('/ride')} />{/if}
        {#if session.me === null}<Button look="floating" icon="person" label="Anmelden" onclick={() => navigate('/login')} children={roomy.current ? signInText : undefined} />
        {:else}<Button look="floating" icon="folder" label="Deine Routen" onclick={() => navigate('/routes')} children={roomy.current ? routesText : undefined} />{/if}
      </Planner>
    {/if}
    <MapSheet bind:open={choosingMap} />
  {:catch}
    <div class="message" role="alert">
      <h2>Die Karte lädt nicht</h2>
      <p>Prüfe deine Internetverbindung und versuche es noch einmal.</p>
      <Button onclick={() => (loading = loadManifest())}>Erneut versuchen</Button>
    </div>
  {/await}{/if}
</main>

{#if view}
  {#await view.load() then { default: Page }}<Page />{/await}
{/if}
<!-- The page about moving leads over by itself. -->
{#if session.me?.moved_to && location.path !== '/server/address'}<Moved to={session.me.moved_to} />{/if}
{#if confirmation.answer}<Confirm answer={confirmation.answer} />{/if}

<style>
  /* A container, so that views can go by their size in relation to the text size. */
  main { position: relative; height: 100%; overflow: clip; container-type: size; }
  /* Stays alive under a page, but nobody gets to it with keyboard or screen reader. */
  .covered { visibility: hidden; }
  /* The page before the map is there: same places, same sizes. */
  .shape { height: 100%; background: var(--fill); }
  .search, .panel { position: absolute; background: var(--surface); }
  .search { z-index: 1; left: 0.8rem; right: 8rem; top: calc(0.8rem + env(safe-area-inset-top)); height: 3rem; border-radius: var(--radius-pill); }
  .panel { inset: auto 0 0; border-radius: 1.8rem 1.8rem 0 0; box-shadow: var(--shadow-sheet); padding: 30px 1.1rem calc(1.6rem + env(safe-area-inset-bottom)); display: grid; gap: 0.9rem; }
  .panel i { height: 2.85rem; border-radius: var(--radius-pill); }
  .panel i + i { height: 1.4rem; width: 75%; }
  @media (min-width: 760px) {
    .search { display: none; }
    .panel { inset: 1rem auto 1rem 1rem; width: min(23rem, 44vw); border-radius: 1.6rem; align-content: start; }
  }
  .message { height: 100%; display: grid; gap: 0.8rem; place-content: center; justify-items: center; text-align: center; padding: 2rem; }
</style>
