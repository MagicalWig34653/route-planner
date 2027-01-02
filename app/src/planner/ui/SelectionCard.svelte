<script lang="ts">
  // What can be done with the point, leg or search result somebody chose.
  import Button from '../../ui/Button.svelte';
  import type { Planner } from '../planner.svelte';
  import { HERE, length } from '../words';

  let { planner }: { planner: Planner } = $props();
  const { plan, selection, route } = $derived(planner);
  const point = $derived(selection?.what === 'point' ? plan.points.findIndex(({ id }) => id === selection.id) : -1);
  const legIndex = $derived(selection?.what === 'leg' ? plan.legs.findIndex(({ id }) => id === selection.id) : -1);
  const leg = $derived(plan.legs[legIndex]);
  const close = () => (planner.selection = null);
  /** Says what was chosen to people who cannot see the map, and returns to where they were. */
  function announce(heading: HTMLElement) {
    const before = document.activeElement as HTMLElement | null;
    heading.focus({ preventScroll: true });
    return () => before?.isConnected && before.focus({ preventScroll: true });
  }
  const title = $derived(selection?.what === 'place' ? selection.name : point >= 0 ? `Punkt ${point + 1}` : `Abschnitt ${legIndex + 1}`);
</script>

{#if selection && (selection.what === 'place' || point >= 0 || leg)}
  <section class="card" aria-label={title}>
    <header>
      <div>
        {#key title}<h2 tabindex="-1" {@attach announce}>{title}</h2>{/key}
        {#if point >= 0}<p class="soft">{plan.points[point].stop?.name ?? planner.nameOf(plan.points[point].at) ?? ''}</p>
        {:else if leg}<p class="soft">{length(route.along[route.legEnds[legIndex]] - route.along[route.legStarts[legIndex]])}{leg.held ? ', festgehalten' : leg.kind === 'drawn' ? ', von Hand gezeichnet' : ''}</p>{/if}
      </div>
      <Button icon="close" label="Schließen" onclick={close} />
    </header>
    {#if selection.what === 'place'}
      <Button look="main" icon="plus" onclick={() => { planner.add(selection.at, selection.name === HERE ? undefined : selection.name); close(); }}>{plan.points.length ? 'Als Punkt setzen' : 'Hier starten'}</Button>
    {:else if point >= 0}
      <p>Ziehe den Punkt auf der Karte, um ihn zu verschieben.</p>
      <Button icon="trash" onclick={() => planner.remove(selection.id)}>Punkt löschen</Button>
    {:else if selection.what === 'leg' && leg}
      {#if leg.held}<p>Diese Strecke bleibt genau so, auch wenn du das Rad wechselst.</p>{/if}
      <div class="actions">
        <Button icon="split" disabled={!planner.lines.has(leg.id)} onclick={() => planner.insert(leg.id, selection.at)}>Punkt einfügen</Button>
        <Button icon={leg.held ? 'unlock' : 'lock'} disabled={!planner.lines.has(leg.id)} onclick={() => planner.hold(leg.id, !leg.held)}>{leg.held ? 'Lösen' : 'Festhalten'}</Button>
        {#if !leg.held}
          <Button icon="pencil" onclick={() => planner.straighten(leg.id, leg.kind !== 'drawn')}>{leg.kind === 'drawn' ? 'Wegen folgen' : 'Gerade Linie'}</Button>
          <Button icon="swap" disabled={!planner.lines.has(leg.id)} onclick={() => planner.turnLeg(leg.id)}>Umdrehen</Button>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .card { background: var(--surface); border-radius: var(--radius-pill); box-shadow: var(--shadow-sheet); padding: 0.9rem 1.1rem 1.1rem; display: grid; gap: 0.7rem; }
  header { display: flex; justify-content: space-between; align-items: start; gap: 1rem; }
  h2 { overflow-wrap: anywhere; outline: none; }
  .actions { display: grid; grid-template-columns: 1fr 1fr; gap: 0.5rem; }
  .actions :global(button) { padding-inline: 0.6rem; }
</style>
