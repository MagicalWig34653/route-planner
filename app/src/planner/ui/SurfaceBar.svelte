<script lang="ts">
  import type { Surface } from '../types';
  import { kilometres, SURFACES } from '../words';

  let { shares, legend = true }: { shares: Record<Surface, number>; legend?: boolean } = $props();
</script>

<div class="bar" aria-hidden="true">
  {#each SURFACES as { surface } (surface)}
    {#if shares[surface] > 0}<i class={surface} style:flex-grow={shares[surface]}></i>{/if}
  {/each}
</div>
<dl aria-label="Belag in Kilometern" class={{ 'visually-hidden': !legend }}>
  {#each SURFACES as { surface, text } (surface)}
    <div><i class={surface} aria-hidden="true"></i><dt>{text}</dt><dd>{kilometres(shares[surface])}<span class="visually-hidden"> Kilometer</span></dd></div>
  {/each}
</dl>

<style>
  .bar { display: flex; gap: 2px; height: 0.85rem; border-radius: 0.5rem; overflow: hidden; }
  .bar i { flex-basis: 0; min-width: 3px; }
  dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8.6rem), 1fr)); gap: 0.15rem 1rem; font-size: 0.88rem; }
  dl div { display: flex; align-items: center; gap: 0.45rem; }
  dl i { width: 1.25rem; height: 0.5rem; border-radius: 0.2rem; flex: none; }
  dd { margin-left: auto; font-weight: 700; font-variant-numeric: tabular-nums; }
  .asphalt { background: var(--asphalt); }
  .rough { background: repeating-linear-gradient(90deg, var(--rough) 0 7px, var(--rough-gap) 7px 10px); }
  .gravel { background: repeating-linear-gradient(90deg, var(--gravel) 0 4px, var(--gravel-gap) 4px 7px); }
  .unknown { background: repeating-linear-gradient(90deg, var(--unknown) 0 2px, var(--unknown-gap) 2px 6px); }
</style>
