<script lang="ts">
  // One step in the form: what to do, how long, how hard.
  import Button from '../ui/Button.svelte';
  import { ZONES, type FormStep } from './plan';

  interface Props { step: FormStep; /** which one it is, for screen readers */ name: string; first: boolean; last: boolean; onmove: (by: 1 | -1) => void; /** none: the only step of a repetition */ onremove?: () => void }
  let { step = $bindable(), name, first, last, onmove, onremove }: Props = $props();
  const id = $props.id();
</script>

<div class="step" role="group" aria-label={name} style:border-color="var(--zone-{step.zone})">
  <div class="top">
    <input class="name" aria-label="{name}: was?" placeholder="Zum Beispiel Einfahren" maxlength={60} bind:value={step.name} />
    <span class="tools">
      <Button look="plain" icon="up" label="{name} nach oben" disabled={first} onclick={() => onmove(-1)} />
      <Button look="plain" icon="down" label="{name} nach unten" disabled={last} onclick={() => onmove(1)} />
      <Button look="plain" icon="trash" label="{name} entfernen" disabled={!onremove} onclick={() => onremove?.()} />
    </span>
  </div>
  <div class="facts">
    <div class="number"><label for="{id}-min">Min</label><input id="{id}-min" type="number" inputmode="numeric" min={0} max={1440} bind:value={step.minutes} /></div>
    <div class="number"><label for="{id}-sec">Sek</label><input id="{id}-sec" type="number" inputmode="numeric" min={0} max={59} bind:value={step.seconds} /></div>
    <div class="zone"><label for="{id}-zone">Bereich</label><select id="{id}-zone" bind:value={step.zone}>{#each ZONES as { zone, text } (zone)}<option value={zone}>{zone} · {text}</option>{/each}</select></div>
  </div>
</div>

<style>
  .step { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.5rem; padding: 0.6rem 0.7rem 0.8rem; border: 2px solid var(--line); border-left-width: 0.45rem; border-radius: 1rem; background: var(--surface); }
  .top, .facts { display: flex; flex-wrap: wrap; gap: 0.4rem 0.6rem; }
  .name { flex: 1 1 7.5rem; }
  .tools { display: flex; flex-wrap: wrap; margin-left: auto; }
  .number { flex: 1 1 3.4rem; }
  .zone { flex: 3 1 8rem; }
  .facts > div { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.2rem; }
  label { font-size: 0.85rem; font-weight: 700; }
  input, select { width: 100%; min-height: 2.85rem; padding: 0.4rem 0.7rem; border: 0; border-radius: 0.8rem; background: var(--fill); }
</style>
