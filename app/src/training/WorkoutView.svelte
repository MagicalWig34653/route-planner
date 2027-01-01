<script lang="ts">
  // One workout or template: its steps, note and route, and everything that can be done with it.
  import { Task } from '../account/task.svelte';
  import { length, metres } from '../planner/words';
  import { isBehind, openRoute } from '../routes/kept.svelte';
  import RoutePicture from '../routes/RoutePicture.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import { changeWorkout, copyWorkout, deleteWorkouts, loadWorkout } from './api';
  import { calendar, undoAdding } from './calendar.svelte';
  import { addDays, isRepeated, minutesText, shortDay, timeText, today, zoneText, type Step, type Workout } from './plan';
  import RoutePicker from './RoutePicker.svelte';
  import Shape from './Shape.svelte';

  let props: { id: number } = $props();
  // Taking something back happens after this page is gone, and its address with it.
  // svelte-ignore state_referenced_locally
  const id = props.id;
  const TITLES = { move: 'Verschieben', copy: 'Kopieren', plan: 'Einplanen', route: 'Route wählen', remove: 'Löschen' };
  const page = new Task(), task = new Task();
  let shown = $state.raw<Workout>(), sheet = $state<keyof typeof TITLES>('move'), open = $state(false), day = $state(''), kept = $state(false);
  const load = async () => (shown = await loadWorkout(id));
  const back = $derived({ path: '/training', text: !shown ? 'Training' : shown.day ? shortDay(shown.day) : 'Vorlagen' });

  function ask(what: keyof typeof TITLES, start = '') {
    day = start;
    task.clear();
    sheet = what;
    open = true;
  }
  /** Back to the calendar, which says what happened. */
  function leave(text: string, undo?: () => Promise<unknown>, day?: string) {
    calendar.tell(text, undo, day);
    open = false;
    navigate('/training');
  }
  const move = async ({ name, day: before }: Workout) => {
    await changeWorkout(id, { day });
    leave(`„${name}“ steht jetzt am ${shortDay(day)}.`, () => changeWorkout(id, { day: before! }), day);
  };
  const copy = async ({ name }: Workout) => {
    const { ids } = await copyWorkout(id, { days: [day] });
    leave(`„${name}“ steht jetzt ${sheet === 'copy' ? 'auch ' : ''}am ${shortDay(day)}.`, undoAdding(ids), day);
  };
  const setRoute = ({ version }: Workout, route_id: number | null, reload: () => Promise<void>) => task.run(async () => {
    try {
      await changeWorkout(id, { version, route_id });
    } catch (error) {
      if (isBehind(error)) await reload(); // the next try is about what is there now
      throw error;
    }
    open = false;
    await reload();
  });
</script>

{#snippet line({ name, seconds, zone }: Step)}
  <li><span><b>{name || zoneText(zone)}</b><small class="soft">Bereich {zone}{name ? `, ${zoneText(zone).toLocaleLowerCase('de')}` : ''}</small></span><b class="time">{timeText(seconds)}</b></li>
{/snippet}

<Page title={shown?.name ?? 'Training'} need="account" {back}>
  <Loaded {load}>
    {#snippet children(workout: Workout, reload)}
      <p class="soft facts">{workout.day ? '' : 'Vorlage, '}{minutesText(workout.minutes)}{workout.load === null ? '' : `, Belastung ${workout.load}`}</p>
      {#if workout.steps.length}
        <Shape steps={workout.steps} large />
        <ol class="steps" aria-label="Schritte">
          {#each workout.steps as part, i (i)}
            {#if isRepeated(part)}
              <li class="group"><b>{part.times}-mal nacheinander</b><ol>{#each part.steps as step, k (k)}{@render line(step)}{/each}</ol></li>
            {:else}{@render line(part)}{/if}
          {/each}
        </ol>
        <p class="soft">Bereich 1 ist ganz locker, 5 ist hart. Belastung heißt: Minuten mal Bereich.</p>
      {/if}
      {#if workout.notes}<Note icon="chat" title="Notiz"><p class="notes">{workout.notes}</p></Note>{/if}
      {#if page.message}<Note alert>{page.message}</Note>{/if}

      {#if workout.route}
        {const route = $derived(workout.route)}
        <section class="route" aria-label="Route">
          <div class="about"><span class="picture"><RoutePicture {route} /></span><div><b>{route.name}</b><br /><span class="soft">{length(route.length_m)}{route.climb_m === null ? '' : `, ${metres(route.climb_m)} bergauf`}{workout.steps.length && route.minutes ? `, etwa ${minutesText(route.minutes)}` : ''}</span></div></div>
          <div class="two">
            <Button icon="map" disabled={page.busy} onclick={() => page.run(async () => { await openRoute(route.id); navigate('/'); })}>Auf der Karte öffnen</Button>
            <Button icon="route" onclick={() => ask('route')}>Route ändern</Button>
          </div>
          <p class="soft">Karte: © OpenStreetMap-Mitwirkende, Gelände: Mapterhorn</p>
        </section>
      {:else}
        {#if !workout.steps.length}<Note icon="route">Die Route zu diesem Training gibt es nicht mehr. Hänge eine andere an oder füge Schritte hinzu.</Note>{/if}
        <Button icon="route" onclick={() => ask('route')}>Route anhängen</Button>
      {/if}

      <div class="two">
        {#if workout.day}
          <Button icon="calendar" onclick={() => ask('move', addDays(workout.day!, 1))}>Verschieben</Button>
          <Button icon="copy" onclick={() => ask('copy', addDays(workout.day!, 7))}>Kopieren</Button>
        {:else}
          <Button look="main" icon="calendar" onclick={() => ask('plan', today())}>Einplanen</Button>
        {/if}
        <Button icon="pencil" onclick={() => navigate(`/training/edit#id=${id}`)}>Bearbeiten</Button>
        {#if workout.day}<Button look={kept ? 'done' : 'quiet'} icon={kept ? 'check' : 'bookmark'} disabled={kept || page.busy} onclick={() => page.run(async () => { await copyWorkout(id, { template: true }); kept = true; })}>{kept ? 'Vorlage gesichert' : 'Als Vorlage sichern'}</Button>{/if}
      </div>
      <Button look="danger" icon="trash" onclick={() => ask('remove')}>{workout.day ? 'Training löschen' : 'Vorlage löschen'}</Button>

      <Sheet title={TITLES[sheet]} bind:open>
        {#if sheet === 'move'}
          <Form {task} action="Verschieben" submit={() => move(workout)}><Field label="Auf welchen Tag?" type="date" bind:value={day} error={task.field('day')} /></Form>
        {:else if sheet === 'copy' || sheet === 'plan'}
          <Form {task} action={TITLES[sheet]} submit={() => copy(workout)}><Field label={sheet === 'copy' ? 'Auf welchen Tag?' : 'An welchem Tag?'} type="date" bind:value={day} error={task.field('day')} /></Form>
        {:else if sheet === 'route'}
          {#if task.message}<Note alert>{task.message}</Note>{/if}
          {#if workout.route && workout.steps.length}<Button disabled={task.busy} onclick={() => setRoute(workout, null, reload)}>Ohne Route fahren</Button>{/if}
          <RoutePicker disabled={task.busy} onpick={(route) => setRoute(workout, route.id, reload)} />
        {:else}
          <p>{workout.day ? `„${workout.name}“ am ${shortDay(workout.day)} wird` : `Die Vorlage „${workout.name}“ wird`} gelöscht. Das lässt sich nicht rückgängig machen.{workout.day ? '' : ' Schon geplante Trainings bleiben.'}</p>
          <Form {task} danger action="Endgültig löschen" submit={async () => { await deleteWorkouts([id]); leave(`„${workout.name}“ ist gelöscht.`); }} />
        {/if}
      </Sheet>
    {/snippet}
  </Loaded>
</Page>

<style>
  .facts { font-size: 1rem; margin-top: -0.8rem; }
  .steps li:not(.group) { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 3.2rem; padding: 0.3rem 0; }
  .steps > li:not(:last-child), .group li:not(:last-child) { border-bottom: 1px solid var(--line); }
  .group { padding: 0.7rem 0; }
  .group ol { margin-top: 0.3rem; padding: 0 0.9rem; border-radius: var(--radius); background: var(--fill); }
  li span { overflow-wrap: anywhere; }
  small { display: block; }
  .time { flex: none; max-width: 50%; text-align: right; }
  .notes { white-space: pre-wrap; }
  .route { display: grid; gap: 0.7rem; }
  .about { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem 1rem; }
  .about > div { flex: 1 1 10rem; overflow-wrap: anywhere; }
  .picture { flex: 0 0 7.5rem; }
  .two { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .two > :global(button) { flex: 1 1 auto; }
</style>
