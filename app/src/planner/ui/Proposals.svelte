<script lang="ts">
  // What was proposed: look, change, take over. Nothing changes the planning before "Übernehmen".
  import Button from '../../ui/Button.svelte';
  import Note from '../../ui/Note.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { germanHours } from '../hours';
  import { STOPS, type Rounds } from '../rounds.svelte';
  import { duration, length, metres } from '../words';
  import SurfaceBar from './SurfaceBar.svelte';

  let { rounds, ontake }: { rounds: Rounds; ontake: () => void } = $props();
  let choosing = $state(false);
  const round = $derived(rounds.shown!);
  const stopWord = $derived(STOPS.find(({ value }) => value === round.stop?.kind)?.text);
</script>

<section aria-label="Vorschläge">
  <header>
    <h3>{rounds.found.length === 1 ? 'Vorschlag' : `${rounds.found.length} Vorschläge`}</h3>
    <Button look="plain" icon="close" onclick={() => rounds.drop()}>Verwerfen</Button>
  </header>
  {#if rounds.found.length > 1}
    <Segmented label="Vorschlag wählen" options={rounds.found.map((_, i) => ({ value: String(i), text: `Runde ${i + 1}` }))} value={String(rounds.index)} onchange={(i) => (rounds.index = Number(i))} />
  {/if}
  <div class="round" role="group" aria-label="Gewählte Runde" aria-live="polite" aria-atomic="true">
    <p class="name">{round.plan.name}</p>
    <div class="figures">
      <strong>{length(round.distance_m)}</strong>
      <p class="soft">{round.climb_m === null ? 'Höhen fehlen' : `${metres(round.climb_m)} bergauf`}<br />etwa {duration(round.minutes)}</p>
    </div>
    {#if round.stop}
      <p><b>{stopWord}{round.stop.name ? `: ${round.stop.name}` : ''}</b>, nach {length(round.stop.at_m)}.
        <span class="soft">{round.stop.opening_hours ? `Geöffnet laut OpenStreetMap: ${germanHours(round.stop.opening_hours)}` : 'Öffnungszeit unbekannt'}</span></p>
    {/if}
    <SurfaceBar shares={round.surfaces} />
    {#if round.steepest_percent !== null || round.big_road_m > 0}
      <p class="soft">
        {#if round.steepest_percent !== null}Steilste 100 m: {round.steepest_percent} %.{/if}
        {#if round.big_road_m > 0}Große Straße: {length(round.big_road_m)}.{/if}
      </p>
    {/if}
    {#if round.passes.length}<Note icon="warning">Über {round.passes.join(' und ')}: Pässe können im Winter gesperrt sein.</Note>{/if}
  </div>
  <Button look="main" icon="check" disabled={rounds.busy} onclick={ontake}>Übernehmen</Button>
  {#if choosing}
    <div class="change" role="group" aria-label="Stopp wählen">
      {#each STOPS as { value, text } (value)}
        <Button disabled={rounds.busy} onclick={() => { choosing = false; void rounds.withStop(value); }}>{text}</Button>
      {/each}
      <Button look="plain" icon="close" label="Ohne Änderung zurück" onclick={() => (choosing = false)} />
    </div>
  {:else}
    <div class="change">
      <Button icon="plus" disabled={rounds.busy} onclick={() => rounds.longer()}>Mehr Kilometer</Button>
      <Button icon="drop" disabled={rounds.busy} onclick={() => (choosing = true)}>Stopp einbauen</Button>
    </div>
  {/if}
  {#if rounds.busy}<p role="status">Wird gesucht …</p>{/if}
  {#if rounds.problem}<Note alert>{rounds.problem}</Note>{/if}
</section>

<style>
  section, .round { display: grid; gap: 0.6rem; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 0.6rem; }
  .name { font-weight: 700; }
  .figures { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem 1rem; }
  strong { font-size: min(2.2rem, 52px); line-height: 1; font-weight: 800; letter-spacing: -0.02em; white-space: nowrap; }
  .change { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .change :global(button:not(.round)) { flex: 1 1 auto; }
</style>
