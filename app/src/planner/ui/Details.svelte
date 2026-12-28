<script lang="ts">
  // Everything that shapes the whole route, below the figures.
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Switch from '../../ui/Switch.svelte';
  import type { Planner } from '../planner.svelte';
  import { kilometres, length } from '../words';
  import PointList from './PointList.svelte';

  interface Props { planner: Planner; onclose: () => void; onshow: (from: number, to: number) => void; onopened: () => void; onproblem: (text: string) => void }
  let { planner, onclose, onshow, onopened, onproblem }: Props = $props();
  const { plan } = $derived(planner);
  let input: HTMLInputElement;
  const MAX_BYTES = 20e6;

  async function open() {
    const file = input.files?.[0];
    if (!file) return;
    try {
      if (file.size > MAX_BYTES) throw new RangeError();
      planner.open(new Uint8Array(await file.arrayBuffer()), file.name);
      onopened();
    } catch (error) {
      onproblem(error instanceof RangeError ? 'Die Datei ist zu groß. Es gehen höchstens 20 MB.' : 'In dieser Datei ist keine Strecke. Nimm eine GPX-Datei mit einem Track oder einer Route.');
    }
    input.value = '';
  }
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
<Switch label="Große Straßen meiden" hint="Bundesstraßen nur, wenn es nicht anders geht" checked={plan.avoidBigRoads} onchange={(avoid) => planner.setAvoidBigRoads(avoid)} />
{#if plan.points.length > 1}
  <Switch label="Zurück zum Start" checked={plan.closed} onchange={(closed) => planner.close(closed)} />
{/if}
{#if plan.points.length}<PointList {planner} onchoose={onclose} />{/if}
<div class="actions">
  {#if plan.points.length > 1}<Button icon="swap" onclick={() => planner.turnAround()}>Umkehren</Button>{/if}
  <Button icon="file" onclick={() => input.click()}>GPX öffnen</Button>
  {#if plan.points.length}<Button icon="trash" onclick={() => { planner.clear(); onclose(); }}>Neu anfangen</Button>{/if}
</div>
<input bind:this={input} type="file" hidden aria-label="GPX-Datei" onchange={open} />

<style>
  .big { background: light-dark(#fff0c2, #4a3a08); border-radius: var(--radius); padding: 0.7rem 0.9rem; }
  h3 { display: flex; align-items: center; gap: 0.5rem; }
  .big button { width: 100%; display: flex; align-items: center; gap: 0.5rem; min-height: var(--tap); border: 0; padding: 0; background: none; cursor: pointer; font-variant-numeric: tabular-nums; }
  .big b { margin-left: auto; }
  .big li + li { border-top: 1px solid light-dark(#e3cd86, #6d5814); }
  .actions { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.5rem; }
  .actions :global(button) { padding-inline: 0.5rem; white-space: nowrap; }
</style>
