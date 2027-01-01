<script lang="ts">
  // Something for a day: a template, a route, or a workout put together by hand.
  import { Task } from '../account/task.svelte';
  import type { Route } from '../routes/kept.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import { addWorkout, copyWorkout, loadTemplates } from './api';
  import { calendar, undoAdding } from './calendar.svelte';
  import { minutesText, shortDay, type Part, type Templates } from './plan';
  import RoutePicker from './RoutePicker.svelte';
  import Shape from './Shape.svelte';

  let { open = $bindable(), day = $bindable(), onadded }: { open: boolean; day: string; onadded: () => Promise<void> } = $props();
  const task = new Task();
  let withRoute = $state(false);
  $effect(() => { if (open) { withRoute = false; task.clear(); } });

  const add = (name: string, make: () => Promise<number[]>) => task.run(async () => {
    const ids = await make();
    calendar.tell(`„${name}“ steht jetzt am ${shortDay(day)}.`, undoAdding(ids), day);
    open = false;
    await onadded();
  });
  const addRoute = (route: Route) => add(route.name, async () => [(await addWorkout({ day, name: route.name, notes: '', steps: [], route_id: route.id })).id]);
  function build() {
    open = false;
    navigate(`/training/edit#day=${day}`);
  }
</script>

{#snippet entry(name: string, minutes: number | null, steps: Part[], choose: () => void)}
  <li><button type="button" class="entry" disabled={task.busy || !day} onclick={choose}>
    <span><b>{name}</b><small class="soft">{minutesText(minutes)}</small></span>{#if steps.length}<Shape {steps} />{/if}
  </button></li>
{/snippet}

<Sheet title={withRoute ? 'Route wählen' : 'Neues Training'} bind:open>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  <Field label="Tag" type="date" bind:value={day} />
  {#if withRoute}
    <Button icon="back" onclick={() => (withRoute = false)}>Andere Trainings</Button>
    <RoutePicker disabled={task.busy || !day} onpick={addRoute} />
  {:else}
    <div class="ways">
      <Button icon="route" onclick={() => (withRoute = true)}>Route fahren</Button>
      <Button icon="pencil" disabled={!day} onclick={build}>Selbst zusammenstellen</Button>
    </div>
    <Loaded load={loadTemplates}>
      {#snippet children(templates: Templates)}
        {#if templates.own.length}
          <h3 id="own-templates">Deine Vorlagen</h3>
          <ul aria-labelledby="own-templates">{#each templates.own as { id, name, minutes, steps } (id)}{@render entry(name, minutes, steps, () => add(name, async () => (await copyWorkout(id, { days: [day] })).ids))}{/each}</ul>
        {/if}
        <h3 id="starters">Fertige Trainings</h3>
        <ul aria-labelledby="starters">{#each templates.starters as { name, notes, minutes, steps } (name)}{@render entry(name, minutes, steps, () => add(name, async () => [(await addWorkout({ day, name, notes, steps })).id]))}{/each}</ul>
      {/snippet}
    </Loaded>
  {/if}
</Sheet>

<style>
  .ways { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .ways > :global(button) { flex: 1 1 auto; }
  h3 { padding-top: 0.3rem; }
  li:not(:last-child) { border-bottom: 1px solid var(--line); }
  .entry { width: 100%; min-height: 3.4rem; display: flex; align-items: center; justify-content: space-between; gap: 0.8rem; padding: 0.4rem 0; border: 0; background: none; text-align: left; cursor: pointer; border-radius: 0.6rem; }
  .entry span { overflow-wrap: anywhere; }
  .entry:active { background: var(--fill); }
  @media (hover: hover) { .entry:hover { background: var(--fill); } }
  .entry:disabled { opacity: 0.45; }
  small { display: block; }
</style>
