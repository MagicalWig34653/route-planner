<script lang="ts">
  // Arranging a ride along a saved route.
  import { getContext } from 'svelte';
  import { api, ApiError } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { loadShelf, type Shelf } from '../routes/kept.svelte';
  import { length as far } from '../planner/words';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Switch from '../ui/Switch.svelte';
  import { navigate } from '../ui/views.svelte';

  let { routeId, suggested }: { routeId: number; suggested: string } = $props();
  /** Next Sunday. */
  function sunday() {
    const day = new Date();
    day.setDate(day.getDate() + (7 - day.getDay() || 7));
    return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, '0')}-${String(day.getDate()).padStart(2, '0')}`;
  }
  // svelte-ignore state_referenced_locally: a suggestion to start with
  let name = $state(suggested), date = $state(sunday()), time = $state('09:00'), short = $state(0), hide = $state(true);
  const task = new Task(), id = $props.id();
  const closeSheet = getContext<() => void>('close-sheet');

  async function arrange() {
    if (!name.trim()) throw new ApiError('Gib der Ausfahrt einen Namen.', 'invalid', 400, 'name');
    if (!date || !time) throw new ApiError('Wähle Tag und Uhrzeit.', 'invalid', 400, 'starts_at');
    const made = await api<{ id: number }>('POST', '/api/rides', { name: name.trim(), starts_at: `${date}T${time}`, route_id: routeId, hide_ends: hide, ...(short && { short_route_id: short }) });
    // The sheet belongs to the map underneath and would lie over the new page.
    closeSheet();
    navigate(`/ride#id=${made.id}`);
  }
</script>

<Loaded load={loadShelf}>
  {#snippet children(shelf: Shelf)}
    {const others = $derived(shelf.routes.filter((route) => route.id !== routeId))}
    <Form {task} action="Ausfahrt anlegen" submit={arrange}>
      <Field label="Name der Ausfahrt" maxlength={100} bind:value={name} error={task.field('name')} />
      <div class="two">
        <Field label="Tag" type="date" bind:value={date} error={task.field('starts_at')} />
        <Field label="Uhrzeit" type="time" bind:value={time} />
      </div>
      {#if others.length}
        <div class="field">
          <label for={id}>Zweite, kürzere Länge</label>
          <select {id} bind:value={short} aria-describedby="{id}-hint">
            <option value={0}>Keine</option>
            {#each others as route (route.id)}<option value={route.id}>{route.name} ({far(route.length_m)})</option>{/each}
          </select>
          <p id="{id}-hint" class={task.field('short_route_id') ? 'error' : 'soft'}>{task.field('short_route_id') || 'Sie muss dort enden, wo die lange endet. Beide kommen gleichzeitig an.'}</p>
        </div>
      {/if}
      <Switch label="Anfang und Ende verbergen" hint="Anfang und Ende fehlen mindestens 500 m weit, damit niemand sieht, wo du wohnst." checked={hide} onchange={(value) => (hide = value)} />
    </Form>
  {/snippet}
</Loaded>

<style>
  .two { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .two > :global(*) { flex: 1 1 8rem; }
  .field { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  select { min-height: 3rem; width: 100%; padding: 0.5rem 0.9rem; border: 0; border-radius: 0.9rem; background: var(--fill); }
  .error { color: var(--accent-text); font-weight: 700; }
</style>
