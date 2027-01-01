<script lang="ts">
  import FeedbackSheet from './feedback/FeedbackSheet.svelte';
  import { feedback, lookForFeedback, restoreDraft } from './feedback/feedback.svelte';
  import Confirm from './account/Confirm.svelte';
  import { confirmation } from './account/confirmation.svelte';
  import LegalLinks from './legal/LegalLinks.svelte';
  import Moved from './account/Moved.svelte';
  import { loadSession, session } from './account/session.svelte';
  import { loadManifest, NoManifest } from './data/manifest';
  import { allItems } from './offline/store';
  import BikeMap from './map/BikeMap.svelte';
  import Planner from './planner/ui/Planner.svelte';
  import MapSheet from './map/MapSheet.svelte';
  import { settings } from './settings.svelte';
  import type { Map as MapLibre } from 'maplibre-gl';
  import { MediaQuery } from 'svelte/reactivity';
  import { tick, untrack } from 'svelte';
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
  const view = $derived(viewFor(location.path)), over = $derived(viewFor(location.over));
  // Back from a page on top, keyboard and screen reader go on where they were.
  $effect.pre(() => {
    if (!location.over) return;
    const link = document.activeElement as HTMLElement | null;
    return () => void tick().then(() => { if (link?.isConnected && !location.over) link.focus({ preventScroll: true }); });
  });
  let failed = false;
  function load() {
    const next = loadManifest();
    failed = false;
    next.catch(() => (failed = true));
    loading = next;
  }
  // The map loads when it is first shown and stays from then on: whoever opens an account page does not wait for it.
  // After a failure it is tried anew on the way back from a page, which may have put it right.
  $effect(() => {
    if (!view) { if (!loading) load(); }
    else if (failed) loading = undefined;
  });

  const signedIn = $derived(!!session.me);
  $effect(() => {
    // Asked once after signing in, not on every page. What one person typed is not for the next.
    if (signedIn) untrack(() => { restoreDraft(session.me!.user.email); void lookForFeedback(); });
    else feedback.ready = false;
  });

  // Without a connection the map still works; pages that need the account say so themselves.
  if (session.me === undefined) loadSession().catch(() => {});
</script>

{#snippet routesText()}Deine Routen{/snippet}
{#snippet trainingText()}Training{/snippet}
{#snippet signInText()}Anmelden{/snippet}

<main class={{ covered: view || over }}>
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
        {#if session.me !== null}<Button look="floating" icon="calendar" label="Training" onclick={() => navigate('/training')} children={roomy.current ? trainingText : undefined} />{/if}
        {#if feedback.ready}<Button look="floating" icon="chat" label="Rückmeldung geben" onclick={() => (feedback.open = true)} />{/if}
      </Planner>
    {/if}
    <MapSheet bind:open={choosingMap} />
  {:catch problem}
    {const answered = $derived(problem instanceof NoManifest)}
    {const user = $derived(answered ? session.me?.user : undefined)}
    <div class="message" role="alert">
      {#if answered && problem.status === 404}
        <h2>Es fehlen Kartendaten</h2>
        <p>Auf diesem Server liegen noch keine Kartendaten.
          {#if user?.is_admin}Lege sie in den Ordner „data“ auf dem Server oder verbinde einen S3-Speicher, in dem sie liegen.
          {:else}Wer den Server betreibt, richtet sie ein.{/if}</p>
      {:else}
        <h2>Die Karte lädt nicht</h2>
        <p>{answered ? 'Der Server antwortet gerade nicht. Versuche es gleich noch einmal.' : 'Prüfe deine Internetverbindung und versuche es noch einmal.'}</p>
      {/if}
      {#if user?.is_admin}<Button look="main" icon="server" onclick={() => navigate('/server/storage')}>Speicher öffnen</Button>{/if}
      <Button onclick={load}>Erneut versuchen</Button>
      {#if answered && session.me === null}<Button look="plain" icon="person" onclick={() => navigate('/login')}>Anmelden</Button>
      {:else if user && !user.is_admin}<Button look="plain" icon="person" onclick={() => navigate('/account')}>Konto</Button>{/if}
      <LegalLinks />
    </div>
  {/await}{/if}
</main>

{#if view}
  <div class="under" inert={!!over}>{#await view.load() then { default: Page }}<Page />{/await}</div>
{/if}
{#if over}
  {#await over.load() then { default: Page }}<Page />{/await}
{/if}
<!-- The page about moving leads over by itself. -->
{#if session.me?.moved_to && location.path !== '/server/address'}<Moved to={session.me.moved_to} />{/if}
<FeedbackSheet />
{#if confirmation.answer}<Confirm answer={confirmation.answer} />{/if}

<style>
  /* A container, so that views can go by their size in relation to the text size. */
  main { position: relative; height: 100%; overflow: clip; container-type: size; }
  /* Stays alive under a page, but nobody gets to it with keyboard or screen reader. */
  .covered { visibility: hidden; }
  .under { display: contents; }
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
  /* Scrolls instead of cutting off when the text is large. */
  .message { height: 100%; overflow: auto; display: grid; gap: 0.8rem; justify-content: center; align-content: safe center; justify-items: center; text-align: center; padding: 2rem; }
  .message p { max-width: 26rem; text-wrap: balance; }
</style>
