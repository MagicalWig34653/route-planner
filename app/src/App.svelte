<script lang="ts">
  import Confirm from './account/Confirm.svelte';
  import { confirmation } from './account/confirmation.svelte';
  import Moved from './account/Moved.svelte';
  import { loadSession, session } from './account/session.svelte';
  import { loadManifest } from './data/manifest';
  import BikeMap from './map/BikeMap.svelte';
  import MapSheet from './map/MapSheet.svelte';
  import { settings } from './settings.svelte';
  import Button from './ui/Button.svelte';
  import { location, navigate, viewFor } from './ui/views.svelte';

  let loading = $state(loadManifest());
  let choosingMap = $state(false);
  const view = $derived(viewFor(location.path));

  // Without a connection the map still works; pages that need the account say so themselves.
  if (session.me === undefined) loadSession().catch(() => {});
</script>

<main class={{ covered: view }}>
  <h1 class="visually-hidden">Routenplaner</h1>
  {#await loading}
    <p class="message" role="status">Karte wird geladen …</p>
  {:then manifest}
    <BikeMap {manifest} kind={settings.map} />
    <div class="tools">
      <Button look="floating" icon="layers" label="Karte wählen" onclick={() => (choosingMap = true)} />
      <Button look="floating" icon="person" label={session.me === null ? 'Anmelden' : 'Konto'} onclick={() => navigate(session.me === null ? '/login' : '/account')} />
    </div>
    <MapSheet bind:open={choosingMap} />
  {:catch}
    <div class="message" role="alert">
      <h2>Die Karte lädt nicht</h2>
      <p>Prüfe deine Internetverbindung und versuche es noch einmal.</p>
      <Button onclick={() => (loading = loadManifest())}>Erneut versuchen</Button>
    </div>
  {/await}
</main>

{#if view}
  {#await view.load() then { default: Page }}<Page />{/await}
{/if}
{#if session.me?.moved_to}<Moved to={session.me.moved_to} />{/if}
{#if confirmation.answer}<Confirm answer={confirmation.answer} />{/if}

<style>
  main { position: relative; height: 100%; }
  /* Stays alive under a page, but nobody gets to it with keyboard or screen reader. */
  .covered { visibility: hidden; }
  .tools { position: absolute; top: calc(0.8rem + env(safe-area-inset-top)); right: 0.8rem; display: grid; gap: 0.6rem; }
  .message { height: 100%; display: grid; gap: 0.8rem; place-content: center; justify-items: center; text-align: center; padding: 2rem; }
</style>
