<script lang="ts">
  // Everything that shapes the whole route, below the figures.
  import LegalLinks from '../../legal/LegalLinks.svelte';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Switch from '../../ui/Switch.svelte';
  import type { Planner } from '../planner.svelte';
  import { kilometres, length } from '../words';
  import OpenFile from './OpenFile.svelte';
  import PointList from './PointList.svelte';

  interface Props { planner: Planner; onclose: () => void; onshow: (from: number, to: number) => void; onopened: () => void; onproblem: (text: string) => void }
  let { planner, onclose, onshow, onopened, onproblem }: Props = $props();
  const { plan } = $derived(planner);
</script>

{#if planner.bigRoads.length}
  <section class="big" aria-label="Große Straßen auf deiner Strecke">
    <h3><Icon name="warning" />Große Straßen</h3>
    <ul>
      {#each planner.bigRoads as { from, to } (from)}
        <li><button type="button" onclick={() => onshow(from, to)}>km {kilometres(from)} bis {kilometres(to)}<b>{length(to - from)}</b><Icon name="chevron" /></button></li>
      {/each}
    </ul>
  </section>
{/if}
<Switch label="Große Straßen meiden" hint="Bundesstraßen nur, wenn es sein muss" checked={plan.avoidBigRoads} onchange={(avoid) => planner.setAvoidBigRoads(avoid)} />
{#if plan.points.length}
  <PointList {planner} onchoose={onclose} />
  <div class="actions">
    {#if plan.points.length > 1}
      <Button icon="swap" onclick={() => planner.turnAround()}>Umkehren</Button>
      <OpenFile {planner} {onopened} {onproblem} />
    {/if}
    <Button icon="trash" onclick={() => { planner.clear(); onclose(); }}>Neu anfangen</Button>
  </div>
{/if}
<LegalLinks />

<style>
  .big { background: light-dark(#fff0c2, #4a3a08); border-radius: var(--radius); padding: 0.7rem 0.9rem; }
  h3 { display: flex; align-items: center; gap: 0.5rem; }
  .big button { width: 100%; display: flex; align-items: center; gap: 0.5rem; min-height: var(--tap); border: 0; padding: 0; background: none; cursor: pointer; font-variant-numeric: tabular-nums; }
  .big b { margin-left: auto; }
  .big li + li { border-top: 1px solid light-dark(#e3cd86, #6d5814); }
  .actions { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.5rem; }
  .actions :global(button) { padding-inline: 0.5rem; white-space: nowrap; }
</style>
