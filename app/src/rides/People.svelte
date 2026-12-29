<script lang="ts">
  // Who comes, where and when.
  import Button from '../ui/Button.svelte';
  import type { Person } from './api';
  import type { Spot } from './meeting';
  import { clock, spotAt, spotName } from './words';

  let { people, spots, onremove }: { people: Person[]; spots: Spot[]; onremove?: (person: Person) => void } = $props();
</script>

<ul aria-label="Wer mitfährt">
  {#each people.toSorted((a, b) => a.time.localeCompare(b.time)) as person (person.id)}
    <li>
      <i aria-hidden="true">{person.name.slice(0, 1).toUpperCase()}</i>
      <span><b>{person.name}{person.is_you ? ' (du)' : ''}</b><small class="soft">{spotName(spotAt(spots, person.at_m), person.at_m)}{person.length === 'short' ? ', kurze Runde' : ''}</small></span>
      <strong>{clock(person.time)}</strong>
      {#if onremove && !person.is_organizer}<Button look="plain" icon="close" label="{person.name} entfernen" onclick={() => onremove(person)} />{/if}
    </li>
  {/each}
</ul>

<style>
  li { display: flex; align-items: center; gap: 0.7rem; min-height: 3.2rem; border-bottom: 1px solid var(--line); }
  i { flex: none; width: 2rem; height: 2rem; border-radius: 50%; display: grid; place-items: center; background: var(--selected); color: var(--on-selected); font-style: normal; font-weight: 800; }
  span { flex: 1; overflow-wrap: anywhere; }
  small { display: block; }
</style>
