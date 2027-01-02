<script lang="ts">
  // Puts the planner on the screen: a panel at the bottom on phones, beside the map on wider screens.
  import type { Map as MapLibre } from 'maplibre-gl';
  import { onMount, untrack, type Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import type { Manifest } from '../../data/manifest';
  import Button from '../../ui/Button.svelte';
  import { location, viewFor } from '../../ui/views.svelte';
  import type { Bounds, Hit } from '../../workers/search.worker';
  import { askService } from '../afar';
  import { Planner } from '../planner.svelte';
  import { Rounds } from '../rounds.svelte';
  import { session } from '../../account/session.svelte';
  import { followName, handOver, isSaved } from '../../routes/kept.svelte';
  import SaveSheet from '../../routes/SaveSheet.svelte';
  import { emptyPlan } from '../plan';
  import InviteSheet from '../../rides/InviteSheet.svelte';
  import { Together } from '../../together/live.svelte';
  import Others from '../../together/Others.svelte';
  import { indexAt } from '../route';
  import type { Coordinate, LonLat } from '../types';
  import { HERE } from '../words';
  import BottomSheet from './BottomSheet.svelte';
  import Details from './Details.svelte';
  import DownloadSheet from './DownloadSheet.svelte';
  import Exits from './Exits.svelte';
  import Notice from './Notice.svelte';
  import OpenFile from './OpenFile.svelte';
  import Overview from './Overview.svelte';
  import Profile from './Profile.svelte';
  import Proposals from './Proposals.svelte';
  import RoundSheet from './RoundSheet.svelte';
  import RouteOnMap from './RouteOnMap.svelte';
  import SearchBox from './SearchBox.svelte';
  import SelectionCard from './SelectionCard.svelte';
  import Shape from './Shape.svelte';

  let { map, manifest, onmaps, children }: { map: MapLibre; manifest: Manifest; onmaps: () => void; /** more buttons on the map */ children: Snippet } = $props();
  const planner = untrack(() => new Planner(manifest, askService));
  const together = new Together(planner);
  const rounds = new Rounds();
  /** Where a round starts: the own position if asked for, else the first point, else the middle of the map. */
  let here = $state<LonLat | null>(null), middle = $state<LonLat | null>(null), startName = $state<string | null>(null);
  const roundStart = (): LonLat => here ?? planner.plan.points[0]?.at ?? middle!;
  function findRound() {
    const [west, south, east, north] = visibleBounds();
    here = null;
    middle = [(west + east) / 2, (south + north) / 2];
    rounds.open();
  }
  $effect(() => {
    if (!rounds.asking) return;
    const at = roundStart();
    startName = null;
    void planner.search.nameAt(at).then((name) => (startName = name), () => {});
  });
  const looseStart = $derived(!here && !planner.plan.points.length);
  const startText = $derived.by(() => {
    if (looseStart) return 'ein Ort nahe der Kartenmitte';
    const what = here ? HERE : 'dein erster Punkt';
    return startName ? `${what}, bei ${startName}` : what;
  });
  function locateStart() {
    navigator.geolocation.getCurrentPosition(
      ({ coords }) => (here = [coords.longitude, coords.latitude]),
      () => (rounds.problem = 'Dein Standort ist gerade nicht zu finden. Erlaube ihn oder setze den ersten Punkt auf die Karte.'),
      { timeout: 15_000, maximumAge: 60_000 },
    );
  }
  // The round that is looked at comes into view.
  $effect(() => {
    const round = rounds.shown;
    if (!round) return;
    untrack(() => {
      high = false;
      planner.selection = null;
    });
    return onceMeasured(() => show(round.lines.flatMap(([, line]) => line.coordinates)));
  });
  function takeRound() {
    rounds.take(planner);
    message = 'Runde übernommen.';
    justOpened = true;
  }
  onMount(() => {
    together.start();
    return () => together.stop();
  });
  $effect(() => { if (together.ended) message = 'Das gemeinsame Planen wurde beendet.'; });
  const wide = new MediaQuery('min-width: 760px');
  let covered = $state(0), noticeHeight = $state(0), high = $state(false), downloading = $state(false), inviting = $state(false), message = $state<string | null>(null);
  let aside: HTMLElement | undefined = $state(), strip: HTMLElement | undefined = $state(), column: HTMLElement | undefined = $state();
  let saving: SaveSheet | undefined = $state();
  const saved = $derived(isSaved(planner.plan));
  const ready = $derived(planner.plan.legs.length > 0 && planner.route.complete);

  /** px around the part of the map that nothing covers. */
  const edges = () => wide.current
    ? { left: (aside?.getBoundingClientRect().right ?? 0) + 8, top: noticeHeight + 24, right: 80, bottom: strip?.offsetHeight ? innerHeight - strip.getBoundingClientRect().top + 8 : 40 }
    : { left: 12, top: 76, right: innerWidth - (column?.getBoundingClientRect().left ?? innerWidth) + 8, bottom: covered + noticeHeight + 12 };

  function visibleBounds(): Bounds {
    const { left, top, right, bottom } = edges(), { clientWidth, clientHeight } = map.getContainer();
    const a = map.unproject([left, clientHeight - bottom]), b = map.unproject([clientWidth - right, top]);
    return [a.lng, a.lat, b.lng, b.lat];
  }

  function show(line: Coordinate[]) {
    if (!line.length) return;
    const lons = line.map(([lon]) => lon), lats = line.map(([, lat]) => lat), room = edges();
    const least = (values: number[]) => values.reduce((a, b) => Math.min(a, b)), most = (values: number[]) => values.reduce((a, b) => Math.max(a, b));
    map.fitBounds([[least(lons), least(lats)], [most(lons), most(lats)]], { padding: { left: room.left + 24, top: room.top + 24, right: room.right + 24, bottom: room.bottom + 24 }, maxZoom: 15.5, duration: 600 });
  }
  /** The panels are measured while the next frame is drawn, so their new height is known in the one after. */
  function onceMeasured(then: () => void) {
    let frame = requestAnimationFrame(() => (frame = requestAnimationFrame(then)));
    return () => cancelAnimationFrame(frame);
  }
  // Ways out that are found somewhere under the panels come into view.
  $effect(() => {
    const { exits } = planner;
    if (!Array.isArray(exits) || !exits.length) return;
    return onceMeasured(() => {
      const [west, south, east, north] = visibleBounds(), lines = exits.flatMap(({ line }) => line.coordinates);
      if (!lines.every(([lon, lat]) => lon > west && lon < east && lat > south && lat < north)) show(lines);
    });
  });
  // The panels grow for the figures and the profile of an opened route, which are there a moment later.
  let justOpened = $state(false);
  $effect(() => {
    if (!justOpened || !planner.finished) return;
    justOpened = false;
    onceMeasured(() => show(planner.route.coordinates));
  });
  function showStretch(from: number, to: number) {
    high = false;
    const { route } = planner;
    show(route.coordinates.slice(indexAt(route, from), indexAt(route, to) + 1));
  }
  function opened() {
    high = false;
    planner.selection = null;
    const gaps = planner.plan.legs.filter(({ kind }) => kind === 'drawn').length;
    message = gaps ? `Geöffnet. ${gaps === 1 ? 'Eine Lücke ist' : `${gaps} Lücken sind`} mit einer geraden Linie geschlossen.` : 'Geöffnet. Die Strecke bleibt genau so, wie sie ist.';
    show(planner.route.coordinates);
    justOpened = true;
  }
  function pick({ name, lon, lat, kind }: Hit) {
    planner.selection = { what: 'place', name, at: [lon, lat] };
    const { left, top, right, bottom } = edges();
    map.easeTo({ center: [lon, lat], zoom: Math.max(map.getZoom(), [12, 13, 14, 14][kind] ?? 15), padding: { left: 0, top: 0, right: 0, bottom: 0 }, offset: [(left - right) / 2, (top - bottom) / 2], duration: 700 });
  }

  // What the page with all routes left for the map.
  $effect(() => {
    if (!planner.restored) return;
    const { open, renamed } = handOver;
    untrack(() => {
      if (renamed) followName(planner, renamed);
      if (open === 'nothing') planner.load(emptyPlan(planner.plan.bike, planner.plan.avoidBigRoads), []);
      else if (open) {
        planner.load(open.plan, open.lines);
        high = false;
        show(planner.route.coordinates);
        justOpened = true;
      }
      handOver.open = handOver.renamed = null;
    });
  });

  let locating = $state(false);
  function locate() {
    locating = true;
    navigator.geolocation.getCurrentPosition(
      ({ coords }) => { locating = false; pick({ name: HERE, lon: coords.longitude, lat: coords.latitude, kind: 15, near: null, town: null }); },
      ({ code }) => { locating = false; message = code === 1 ? 'Dein Standort ist gesperrt. Erlaube ihn in den Einstellungen des Browsers.' : 'Dein Standort ist gerade nicht zu finden.'; },
      { timeout: 15_000, maximumAge: 60_000 },
    );
  }

  function keys(event: KeyboardEvent) {
    // not while another page lies on top
    if (viewFor(location.path) || location.over || (event.target as HTMLElement).closest?.('input, dialog')) return;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      if (event.shiftKey) planner.redo();
      else planner.undo();
    } else if (event.key === 'Escape') planner.selection = null;
  }
  onMount(() => {
    const save = () => document.visibilityState === 'hidden' && planner.saveNow();
    document.addEventListener('visibilitychange', save);
    return () => document.removeEventListener('visibilitychange', save);
  });
  $effect(() => { if (planner.selection) high = false; });
  // Scale and sources stay visible above the panel.
  $effect(() => {
    const { style } = map.getContainer();
    style.setProperty('--map-bottom', wide.current ? '0' : `${covered}px`);
    style.setProperty('--map-left', wide.current ? 'calc(min(23rem, 44vw) + 1.2rem)' : '0');
  });
</script>

<svelte:window onkeydown={keys} />
{#if planner.restored}<RouteOnMap {map} {planner} proposal={rounds.shown} />{/if}

{#snippet search()}<SearchBox {planner} bounds={visibleBounds} onpick={pick} />{/snippet}
{#snippet downloadButton()}
  {#if planner.plan.points.length > 1}
    <div class="keep">
      <Button look={saved ? 'done' : session.me ? 'main' : 'quiet'} icon={saved ? 'check' : 'bookmark'} disabled={!planner.finished || saved || saving?.isBusy()} aria-busy={saving?.isBusy()} onclick={() => saving?.start()}>{saved ? 'Gesichert' : 'Sichern'}</Button>
      <Button look={session.me ? 'quiet' : 'main'} icon="download" disabled={!ready} onclick={() => (downloading = true)}>Herunterladen</Button>
      {#if session.me && saved}<Button icon="person" onclick={() => (inviting = true)}>Einladen</Button>{/if}
    </div>
  {/if}
{/snippet}
{#snippet proposals()}<Proposals {rounds} ontake={takeRound} />{/snippet}
{#snippet shape()}<Shape {planner} onfind={findRound}>{#snippet file()}<OpenFile {planner} onopened={opened} onproblem={(text) => (message = text)} />{/snippet}</Shape>{/snippet}
{#snippet details()}<Details {planner} onclose={() => (high = false)} onshow={showStretch} onopened={opened} onproblem={(text) => (message = text)} />{/snippet}
{#snippet tools()}
  <Button look="floating" icon="layers" label="Karte wählen" onclick={onmaps} />
  <Button look="floating" icon="undo" label="Rückgängig" disabled={!planner.canUndo} onclick={() => planner.undo()} />
  <Button look="floating" icon="redo" label="Wiederholen" disabled={!planner.canRedo} onclick={() => planner.redo()} />
  <Button look="floating" icon="locate" label="Mein Standort" disabled={locating} onclick={locate} />
  {@render children()}
{/snippet}

{#if wide.current}
  <aside bind:this={aside} aria-label="Strecke">
    {@render search()}
    <div class="scroll">
      {#if rounds.shown}
        {@render proposals()}
      {:else}
        <Overview {planner} />
        {@render shape()}
        {@render downloadButton()}
        {@render details()}
      {/if}
    </div>
  </aside>
  <div class="tools">{@render tools()}</div>
  <div class="over wide">
    <Others {map} others={together.others} />
    <div bind:offsetHeight={noticeHeight}><Notice {planner} bind:message /></div>
    <SelectionCard {planner} />
  </div>
  {#if planner.profile && !planner.troubles.size && !rounds.shown}
    <div class="strip" bind:this={strip}><Profile {planner} /><Exits {planner} /></div>
  {/if}
{:else}
  <div class="top"><div class="finding">{@render search()}<Others {map} others={together.others} /></div><!-- proposals need the height; nothing may lie over their buttons -->
    {#if !rounds.shown}<div class="column" bind:this={column}>{@render tools()}</div>{/if}</div>
  <!-- what is proposed has to be seen on the map before it is taken -->
  <BottomSheet bind:visible={covered} bind:high most={rounds.shown ? 0.58 : undefined}>
    {#snippet first()}
      {#if rounds.shown}{@render proposals()}{:else}
      <Overview {planner}>
        {#if planner.profile && !planner.troubles.size}<Profile {planner} /><Exits {planner} />{/if}
      </Overview>
      <!-- like the legend, this makes room for the ways out -->
      {#if planner.exits === null}{@render shape()}{/if}
      {@render downloadButton()}
      {/if}
    {/snippet}
    {#snippet more()}{#if !rounds.shown}{@render details()}{/if}{/snippet}
  </BottomSheet>
  <div class="over bottom" style:bottom="{planner.selection ? 0 : covered}px">
    <div class="notice" bind:offsetHeight={noticeHeight}><Notice {planner} bind:message /></div>
    <SelectionCard {planner} />
  </div>
{/if}
<SaveSheet bind:this={saving} {planner} />
<RoundSheet {rounds} start={roundStart} loose={looseStart} {startText} bike={planner.plan.bike} avoidBigRoads={planner.plan.avoidBigRoads} onbike={(bike) => planner.setBike(bike)} onlocate={locateStart} />
<DownloadSheet {planner} bind:open={downloading} />
<InviteSheet {planner} bind:open={inviting} />

<style>
  .top { position: absolute; z-index: 2; top: calc(0.8rem + env(safe-area-inset-top)); left: 0.8rem; right: 0.8rem; display: flex; gap: 0.6rem; align-items: start; pointer-events: none; }
  .top > :global(*) { pointer-events: auto; }
  .column { display: grid; gap: 0.55rem; }
  .finding { flex: 1; display: grid; gap: 0.55rem; min-width: 0; }
  @container (max-height: 44.7rem) { .column { grid-auto-flow: column; grid-template-rows: repeat(3, auto); direction: rtl; } }
  .column, .tools { pointer-events: none; }
  .column > :global(*), .tools > :global(*) { pointer-events: auto; }
  .over { position: absolute; left: 0; right: 0; pointer-events: none; }
  @container (max-height: 44.7rem) { .bottom { z-index: 3; } } /* little height (small phone, large text): a message can reach up to the buttons and lies over them until closed */
  /* beside the column of map buttons, which reaches down this far when the sheet below is tall */
  .notice { padding: 0 4.8rem 0.7rem 0.8rem; }
  @container (max-height: 44.7rem) { .notice { padding-right: 8.2rem; } } /* two columns of buttons there */
  .over > :global(*) { pointer-events: auto; }
  .bottom > :global(.card) { border-radius: 1.8rem 1.8rem 0 0; padding-bottom: calc(1.2rem + env(safe-area-inset-bottom)); }
  aside { position: absolute; left: 1rem; top: 1rem; bottom: 1rem; width: min(23rem, 44vw); background: var(--surface); border-radius: 1.6rem; box-shadow: 0 2px 18px light-dark(#0d3b4530, #000000a0); padding: 1rem 0 0; display: flex; flex-direction: column; --search-fill: var(--fill); --search-shadow: none; }
  aside > :global(.search) { flex: none; margin: 0 1.1rem 0.8rem; }
  .scroll { flex: 1; min-height: 0; overflow: auto; display: grid; grid: auto-flow max-content / minmax(0, 1fr); gap: 0.75rem; align-content: start; padding: 0 1.1rem 1.1rem; }
  /* Wide as their words need, then side by side if there is room. */
  .keep { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .keep > :global(button) { flex: 1 1 auto; }
  .tools { position: absolute; right: 1rem; top: 1rem; display: grid; justify-items: end; gap: 0.55rem; }
  .wide { left: calc(min(23rem, 44vw) + 2rem); right: 4.6rem; top: 1rem; display: grid; gap: 0.6rem; justify-items: center; }
  .wide > :global(*) { width: min(100%, 25rem); }
  /* A phone held sideways: two columns of buttons instead of one that runs off the screen. */
  @container (max-height: 30rem) {
    .tools { grid-auto-flow: column; grid-template-rows: repeat(4, auto); direction: rtl; align-items: start; }
    .wide { right: 8.4rem; }
  }
  .strip { position: absolute; left: calc(min(23rem, 44vw) + 2rem); right: 1rem; bottom: 2.2rem; background: var(--surface); border-radius: 1.4rem; box-shadow: 0 2px 18px light-dark(#0d3b4530, #000000a0); padding: 0.8rem 1.1rem; display: grid; gap: 0.6rem 1.4rem; }
  @media (min-width: 1100px) { .strip:has(:global(h3)) { grid-template-columns: 1fr 16rem; } }
</style>
