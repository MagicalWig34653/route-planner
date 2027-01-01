<script lang="ts">
  // All points in riding order, with the legs between them.
  import Icon from '../../ui/Icon.svelte';
  import type { Planner } from '../planner.svelte';
  import { placeAt } from '../route';
  import { germanHours } from '../hours';
  import { length } from '../words';

  let { planner, onchoose }: { planner: Planner; onchoose: () => void } = $props();
  const { plan, route } = $derived(planner);
  const reached = $derived(plan.points.map((_, i) => route.along[i < route.legStarts.length ? route.legStarts[i] : route.coordinates.length - 1]));

  function choosePoint(id: string) {
    planner.selection = { what: 'point', id };
    onchoose();
  }
  function chooseLeg(i: number) {
    const [lon, lat] = placeAt(route, (route.along[route.legStarts[i]] + route.along[route.legEnds[i]]) / 2);
    planner.selection = { what: 'leg', id: plan.legs[i].id, at: [lon, lat] };
    onchoose();
  }
  const legLength = (i: number) => route.along[route.legEnds[i]] - route.along[route.legStarts[i]];
</script>

<ol aria-label="Punkte und Abschnitte">
  {#each plan.points as { id, at, stop }, i (id)}
    <li>
      <button class="point" type="button" onclick={() => choosePoint(id)}>
        <span class="number">{i + 1}</span>
        <span>{stop?.name ?? planner.nameOf(at) ?? `Punkt ${i + 1}`}{#if stop}<small class="soft">{stop.opening_hours ? `Geöffnet laut OpenStreetMap: ${germanHours(stop.opening_hours)}` : 'Öffnungszeit unbekannt'}</small>{/if}<small class="soft">{i === 0 ? (plan.closed ? 'Start und Ziel' : 'Start') : i === plan.points.length - 1 && !plan.closed ? `Ziel, nach ${length(reached[i])}` : `nach ${length(reached[i])}`}</small></span>
      </button>
      {#if plan.legs[i]}
        <button class="leg soft" type="button" onclick={() => chooseLeg(i)} aria-label="Abschnitt {i + 1}, {length(legLength(i))}{plan.legs[i].held ? ', festgehalten' : ''}">
          {#if plan.legs[i].held}<Icon name="lock" />{:else if plan.legs[i].kind === 'drawn'}<Icon name="pencil" />{/if}
          {length(legLength(i))}<Icon name="chevron" />
        </button>
      {/if}
    </li>
  {/each}
</ol>

<style>
  li { display: flex; flex-wrap: wrap; align-items: center; border-top: 1px solid var(--line); }
  li:first-child { border-top: 0; }
  button { border: 0; background: none; text-align: left; min-height: 3.1rem; cursor: pointer; border-radius: 0.6rem; }
  .point { flex: 1 1 11rem; display: flex; align-items: center; gap: 0.7rem; padding: 0.3rem 0; font-weight: 700; }
  .point > :last-child { overflow-wrap: anywhere; hyphens: auto; }
  small { display: block; font-weight: 400; }
  .number { width: 1.75rem; height: 1.75rem; border-radius: 50%; background: var(--action); color: var(--on-action); display: grid; place-items: center; font-weight: 800; font-size: 0.85rem; flex: none; }
  .leg { margin-left: auto; display: flex; align-items: center; gap: 0.3rem; padding: 0 0 0 0.6rem; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .leg :global(svg) { width: 1.05em; height: 1.05em; }
  @media (hover: hover) { button:hover { background: var(--fill); } }
</style>
