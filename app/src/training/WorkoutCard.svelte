<script lang="ts">
  // One workout on its day. Leads to its page; on wide screens it can also be dragged to another day.
  import { length } from '../planner/words';
  import { navigate } from '../ui/views.svelte';
  import { minutesText, type Workout } from './plan';
  import Shape from './Shape.svelte';

  let { workout, narrow = false, onpick }: { workout: Workout; /** in a column or a cell */ narrow?: boolean; /** makes it draggable */ onpick?: (workout: Workout) => void } = $props();
  const href = $derived(`/training/workout#id=${workout.id}`);
  const facts = $derived([minutesText(workout.minutes), workout.route && length(workout.route.length_m)].filter((fact) => fact).join(', '));
</script>

<a {href} class={{ narrow }} draggable={!!onpick} ondragstart={(event) => { event.dataTransfer!.effectAllowed = 'move'; event.dataTransfer!.setData('text/plain', workout.name); onpick?.(workout); }}
  onclick={(event) => { if (event.metaKey || event.ctrlKey || event.shiftKey) return; event.preventDefault(); navigate(href); }}>
  <span class="text"><b>{workout.name}</b><small>{facts}</small></span>
  {#if workout.steps.length}<Shape steps={workout.steps} />{/if}
</a>

<style>
  a { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem 0.7rem; min-height: 3.4rem; padding: 0.5rem 0.8rem; border-radius: 1rem; background: var(--fill); text-decoration: none; }
  a:active { background: var(--fill-pressed); }
  @media (hover: hover) { a:hover { background: var(--fill-pressed); } }
  .text { flex: 1 1 5.5rem; overflow-wrap: anywhere; hyphens: auto; }
  .narrow .text { flex: none; }
  b { display: block; line-height: 1.2; }
  small { color: var(--ink-soft); font-size: 0.85rem; }
  .narrow { flex-flow: column; align-items: stretch; gap: 0.4rem; padding: 0.5rem 0.6rem; font-size: 0.92rem; }
  .narrow > :global(span[aria-hidden]) { width: 100%; }
</style>
