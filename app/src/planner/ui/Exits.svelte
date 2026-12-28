<script lang="ts">
  import Icon from '../../ui/Icon.svelte';
  import type { Planner } from '../planner.svelte';
  import { length } from '../words';

  let { planner }: { planner: Planner } = $props();
</script>

<section aria-label="Abkürzen" aria-live="polite">
  {#if planner.marked !== null}
    <h3>Abkürzen bei {length(planner.marked)}</h3>
    {#if planner.exits === 'searching' || planner.exits === null}
      <p class="soft">Wege werden gesucht …</p>
    {:else}
      {#each planner.exits as { kind, name, metres } (kind)}
        <p><Icon name={kind === 'start' ? 'home' : 'train'} /><span>{kind === 'start' ? 'zurück zum Start' : `Bahnhof ${name.replace(/^Bahnhof /, '')}`}</span><b>{length(metres)}</b></p>
      {/each}
      {#if !planner.exits.length}<p class="soft">Von hier kennt die Karte keinen Weg zurück.</p>
      {:else if !planner.exits.some(({ kind }) => kind === 'station')}<p class="soft">In der Nähe ist kein Bahnhof.</p>{/if}
    {/if}
  {/if}
</section>

<style>
  section { display: grid; gap: 0.3rem; align-content: center; font-size: 0.92rem; }
  section:not(:has(h3)) { position: absolute; } /* keeps announcing, takes no room */
  p { display: flex; align-items: center; gap: 0.5rem; }
  b { margin-left: auto; white-space: nowrap; }
</style>
