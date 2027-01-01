<script lang="ts">
  // What was proposed: look, change, take over. Nothing changes the planning before "Übernehmen".
  import Button from '../../ui/Button.svelte';
  import Note from '../../ui/Note.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { germanHours } from '../hours';
  import { STOPS, type Rounds } from '../rounds.svelte';
  import { duration, length, metres } from '../words';
  import Problem from './Problem.svelte';
  import Searching from './Searching.svelte';
  import SurfaceBar from './SurfaceBar.svelte';

  let { rounds, ontake }: { rounds: Rounds; ontake: () => void } = $props();
  let choosing = $state(false), section: HTMLElement;
  // New proposals are read from the top, wherever the last button was.
  $effect(() => {
    void rounds.found;
    section.closest('.scroller, .scroll')?.scrollTo(0, 0);
  });
  const round = $derived(rounds.shown!);
  const stopWord = $derived(STOPS.find(({ value }) => value === round.stop?.kind)?.text);
  // Each choice says what it is; two of the same length also say how much they climb.
  const choices = $derived(rounds.found.map((one, i) => {
    const alike = rounds.found.some((other, j) => i !== j && length(other.distance_m) === length(one.distance_m));
    return { value: String(i), text: alike && one.climb_m !== null ? `${length(one.distance_m)}, ${metres(one.climb_m)}` : length(one.distance_m) };
  }));
  const steep = $derived((round.steepest_percent ?? 0) >= 15);
  const busyRoad = $derived(round.big_road_m > round.distance_m / 10);
</script>

<section aria-label="Vorschläge" bind:this={section}>
  <header>
    <h3>{rounds.found.length === 1 ? 'Vorschlag' : `${rounds.found.length} Vorschläge`}</h3>
    <Button look="plain" icon="close" onclick={() => rounds.drop()}>Verwerfen</Button>
  </header>
  {#if rounds.found.length > 1}
    <Segmented label="Vorschlag wählen" options={choices} value={String(rounds.index)} onchange={(i) => (rounds.index = Number(i))} />
  {/if}
  <div class="round" role="group" aria-label="Gewählte Runde" aria-live="polite" aria-atomic="true">
    <p class="name">{round.plan.name}</p>
    <div class="figures">
      <strong>{length(round.distance_m)}</strong>
      <p class="soft">{round.climb_m === null ? 'Höhen fehlen' : `${metres(round.climb_m)} bergauf`}<br />etwa {duration(round.minutes)}</p>
    </div>
    {#if round.stop}
      <p><b>{stopWord}{round.stop.name ? `: ${round.stop.name}` : ''}</b>, nach {length(round.stop.at_m)}.
        {#if round.stop.opening_hours}<span class="soft">Geöffnet laut OpenStreetMap: {germanHours(round.stop.opening_hours)}</span>
        {:else if round.stop.kind !== 'water'}<span class="soft">Öffnungszeit unbekannt</span>{/if}</p>
    {/if}
    {#if round.stop?.closed_now}<Note icon="warning">Um diese Jahreszeit laut OpenStreetMap geschlossen.</Note>{/if}
    {#if steep || busyRoad}
      <Note icon="warning">{#if steep}Steil: bis {round.steepest_percent} %.{/if} {#if busyRoad}{length(round.big_road_m)} auf großer Straße.{/if}</Note>
    {/if}
    {#if round.passes.length}<Note icon="warning">Über {round.passes.join(' und ')}: Pässe können im Winter gesperrt sein.</Note>{/if}
    <!-- Stays at the lower edge while its place is further down, however much there is to read above. -->
    <div class="take"><Button look="main" icon="check" disabled={rounds.busy} onclick={ontake}>Übernehmen</Button></div>
    <SurfaceBar shares={round.surfaces} />
    {#if (!steep && round.steepest_percent !== null) || (!busyRoad && round.big_road_m > 0)}
      <p class="soft">
        {#if !steep && round.steepest_percent !== null}Steilste 100 m: {round.steepest_percent} %.{/if}
        {#if !busyRoad && round.big_road_m > 0}Große Straße: {length(round.big_road_m)}.{/if}
      </p>
    {/if}
  </div>
  {#if choosing}
    <div class="change" role="group" aria-label="Stopp wählen">
      {#each STOPS as { value, text } (value)}
        <Button disabled={rounds.busy} onclick={() => { choosing = false; void rounds.withStop(value); }}>{text}</Button>
      {/each}
      <Button look="plain" icon="close" label="Ohne Änderung zurück" onclick={() => (choosing = false)} />
    </div>
  {:else}
    <div class="change">
      <Button icon="plus" disabled={rounds.busy} onclick={() => rounds.longer()}>Mehr Kilometer (etwa {Math.round(rounds.longerKm)} km)</Button>
      <Button icon="drop" disabled={rounds.busy} onclick={() => (choosing = true)}>Stopp einbauen</Button>
    </div>
  {/if}
  {#if rounds.busy}<Searching text="Wird gesucht …" oncancel={() => rounds.cancel()} />{/if}
  {#if rounds.problem}<Problem text={rounds.problem} />{/if}
</section>

<style>
  section { display: grid; gap: 0.6rem; }
  /* not a grid: what sticks may travel over all of it */
  .round { display: flex; flex-direction: column; gap: 0.6rem; }
  .take { display: grid; position: sticky; bottom: env(safe-area-inset-bottom); padding-block: 0.25rem; background: var(--surface); }
  header :global(button) { flex: none; white-space: nowrap; }
  header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.6rem; }
  .name { font-weight: 700; }
  .figures { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem 1rem; }
  strong { font-size: min(2.2rem, 52px); line-height: 1; font-weight: 800; letter-spacing: -0.02em; white-space: nowrap; }
  .change { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .change :global(button:not(.round)) { flex: 1 1 auto; }
</style>
