<script lang="ts">
  // The training calendar: a week, a month, or the templates.
  import { MediaQuery } from 'svelte/reactivity';
  import { count } from '../account/format';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import AddSheet from './AddSheet.svelte';
  import { changeWorkout, copyWeek, loadPlan } from './api';
  import { calendar, undoAdding } from './calendar.svelte';
  import { addDays, addMonths, dayNumber, longDay, minutesText, mondayOf, monthText, monthWeeks, planned, shortDay, span, today, weekday, weekOf, type Workout } from './plan';
  import TemplateList from './TemplateList.svelte';
  import WorkoutCard from './WorkoutCard.svelte';

  const wide = new MediaQuery('min-width: 900px');
  const task = new Task(), copying = new Task();
  let adding = $state(false), addDay = $state(today()), copyOpen = $state(false), target = $state('');
  /** What is being dragged, and the day it is over. */
  let dragged = $state.raw<Workout | null>(null), over = $state<string | null>(null);

  let now = $state(today());
  /** The app may stay open over midnight. */
  const load = () => {
    now = today();
    return loadPlan(from, to);
  };
  const isMonth = $derived(calendar.mode === 'month');
  const weeks = $derived(isMonth ? monthWeeks(calendar.day) : [weekOf(calendar.day)]);
  const from = $derived(weeks[0][0]), to = $derived(weeks[weeks.length - 1][6]);
  const title = $derived(isMonth ? monthText(calendar.day) : span(from));
  const showsToday = $derived(isMonth ? calendar.day.slice(0, 7) === now.slice(0, 7) : from <= now && now <= to);
  const on = (plan: Workout[], day: string) => plan.filter((workout) => workout.day === day);
  /** Days around the month are there to fill its weeks and do not count. */
  const counted = (plan: Workout[]) => (isMonth ? plan.filter(({ day }) => day!.slice(0, 7) === calendar.day.slice(0, 7)) : plan);

  function go(by: number) {
    calendar.news = null;
    calendar.show(calendar.mode, isMonth ? addMonths(calendar.day, by) : addDays(calendar.day, by * 7));
  }
  function show(mode: typeof calendar.mode) {
    calendar.news = null;
    calendar.show(mode);
  }
  function add(day: string) {
    addDay = day;
    adding = true;
  }
  /** A day of what is shown: today if it is there, else the first. */
  const likelyDay = () => (calendar.mode === 'templates' || showsToday ? now : isMonth ? calendar.day : from);

  const drop = (day: string, reload: () => Promise<void>) => {
    const workout = dragged;
    dragged = over = null;
    if (!workout || workout.day === day) return;
    void task.run(async () => {
      await changeWorkout(workout.id, { day });
      calendar.news = { text: `„${workout.name}“ steht jetzt am ${shortDay(day)}.`, undo: () => changeWorkout(workout.id, { day: workout.day! }) };
      await reload();
    });
  };
  const dropping = (day: string, reload: () => Promise<void>) => ({
    ondragover: (event: DragEvent) => { if (dragged) { event.preventDefault(); over = day; } },
    ondragleave: () => { if (over === day) over = null; },
    ondrop: (event: DragEvent) => { event.preventDefault(); drop(day, reload); },
  });
  const undo = (reload: () => Promise<void>) => task.run(async () => {
    await calendar.news!.undo!();
    calendar.news = null;
    await reload();
  });
  function askWhereTo() {
    target = addDays(from, 7);
    copying.clear();
    copyOpen = true;
  }
  async function copyShown() {
    const { ids } = await copyWeek(from, target);
    copyOpen = false;
    calendar.tell(`${count(ids.length, 'Training', 'Trainings')} in die Woche vom ${span(target)} kopiert.`, undoAdding(ids), target);
  }
</script>

{#snippet plus(day: string)}<Button look="plain" icon="plus" label="Training am {longDay(day)} hinzufügen" onclick={() => add(day)} />{/snippet}

<Page title="Training" need="account" wide={calendar.mode !== 'templates'} tabs>
  {#snippet corner()}<Button look="plain" icon="person" onclick={() => navigate('/account')}>Konto</Button>{/snippet}
  {#snippet actions()}<Button look="main" icon="plus" onclick={() => (calendar.mode === 'templates' ? navigate('/training/edit#template') : add(likelyDay()))}>{calendar.mode === 'templates' ? 'Neue Vorlage' : 'Neu'}</Button>{/snippet}
  <div class="modes"><Segmented label="Ansicht" options={[{ value: 'week', text: 'Woche' }, { value: 'month', text: 'Monat' }, { value: 'templates', text: 'Vorlagen' }]} value={calendar.mode} onchange={show} /></div>
  {#if calendar.mode === 'templates'}
    <TemplateList />
  {:else}
    <div class="turn">
      <Button look="plain" icon="back" label={isMonth ? 'Vorheriger Monat' : 'Vorherige Woche'} onclick={() => go(-1)} />
      <h2 aria-live="polite">{title}</h2>
      <Button look="plain" icon="chevron" label={isMonth ? 'Nächster Monat' : 'Nächste Woche'} onclick={() => go(1)} />
      {#if !showsToday}<Button onclick={() => { calendar.news = null; calendar.show(calendar.mode, now); }}>Heute</Button>{/if}
    </div>
    {#key `${from} ${to}`}
      <Loaded {load} every={() => 20_000}>
        {#snippet children(plan: Workout[], reload)}
          {const sum = $derived(counted(plan))}
          {#if calendar.news}
            <div class="news" role="status"><span>{calendar.news.text}</span>{#if calendar.news.undo}<Button icon="undo" disabled={task.busy} onclick={() => undo(reload)}>Rückgängig</Button>{/if}</div>
          {/if}
          {#if task.message}<Note alert>{task.message}</Note>{/if}
          {#if sum.length}<p class="soft">{count(sum.length, 'Training', 'Trainings')}, {minutesText(planned(sum))} geplant</p>
          {:else}<Note icon="calendar" title={isMonth ? 'In diesem Monat ist noch nichts geplant' : 'In dieser Woche ist noch nichts geplant'}>Tippe bei einem Tag auf das Plus. Du kannst ein fertiges Training nehmen, eine deiner Routen fahren oder selbst eins zusammenstellen.</Note>{/if}

          {#if isMonth || wide.current}
            <div class={['grid', { small: !wide.current, month: isMonth }]}>
              {#if isMonth}{#each weeks[0] as day (day)}<span class="head" aria-hidden="true">{weekday(day)}</span>{/each}{/if}
              {#each weeks.flat() as day (day)}
                {const workouts = $derived(on(plan, day))}
                {#if wide.current}
                  <section class={['cell', { other: isMonth && day.slice(0, 7) !== calendar.day.slice(0, 7), over: over === day }]} aria-label={longDay(day)} {...dropping(day, reload)}>
                    <header><span class={{ now: day === now }}>{#if !isMonth}<small>{weekday(day)}</small> {/if}<b>{dayNumber(day)}</b></span>{@render plus(day)}</header>
                    {#each workouts as workout (workout.id)}<WorkoutCard {workout} narrow onpick={(workout) => (dragged = workout)} />{/each}
                  </section>
                {:else}
                  <button type="button" class={['pick', { other: day.slice(0, 7) !== calendar.day.slice(0, 7) }]} aria-pressed={calendar.day === day} aria-label="{longDay(day)}, {workouts.length ? count(workouts.length, 'Training', 'Trainings') : 'frei'}" onclick={() => calendar.show('month', day)}>
                    <b class={{ now: day === now }}>{dayNumber(day)}</b><span class="dots">{#each workouts.slice(0, 3) as { id } (id)}<i></i>{/each}</span>
                  </button>
                {/if}
              {/each}
            </div>
          {/if}
          {#if !wide.current}
            <ul class="days" aria-label="Tage">
              {#each isMonth ? [calendar.day] : weeks[0] as day (day)}
                {const workouts = $derived(on(plan, day))}
                <li aria-label={longDay(day)}>
                  <span class={['date', { now: day === now }]} aria-hidden="true"><b>{dayNumber(day)}</b><small>{weekday(day)}</small></span>
                  <div class="workouts">{#each workouts as workout (workout.id)}<WorkoutCard {workout} />{:else}<span class="soft">Frei</span>{/each}</div>
                  {@render plus(day)}
                </li>
              {/each}
            </ul>
          {/if}
          {#if !isMonth && plan.length}<div class="more"><Button icon="copy" onclick={askWhereTo}>Woche kopieren</Button></div>{/if}
          <AddSheet bind:open={adding} bind:day={addDay} onadded={reload} />
        {/snippet}
      </Loaded>
    {/key}
    <Sheet title="Woche kopieren" bind:open={copyOpen}>
      <p>Alle Trainings vom {span(from)} kommen in der anderen Woche dazu. Was dort schon steht, bleibt.</p>
      <Form task={copying} action="Kopieren" submit={copyShown}>
        <div class="field">
          <label for="target-week">Wohin?</label>
          <select id="target-week" bind:value={target}>{#each Array.from({ length: 12 }, (_, i) => addDays(from, 7 * (i + 1))) as monday (monday)}<option value={monday}>{span(monday)}{monday === mondayOf(now) ? ' (diese Woche)' : ''}</option>{/each}</select>
        </div>
      </Form>
    </Sheet>
  {/if}
</Page>

<style>
  .modes { max-width: 30rem; width: 100%; }
  .turn { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem 0.4rem; margin-left: -0.6rem; }
  h2 { flex: 1 1 8rem; max-width: 14rem; font-size: 1.15rem; text-align: center; }
  .news { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem 1rem; padding: 0.5rem 0.6rem 0.5rem 1rem; border-radius: var(--radius); border: 2px solid var(--zone-2); }
  .news span { flex: 1 1 12rem; overflow-wrap: anywhere; }

  .days li { display: flex; align-items: center; gap: 0.7rem; padding: 0.3rem 0; min-height: 4rem; }
  .days li:not(:last-child) { border-bottom: 1px solid var(--line); }
  .date { flex: 0 0 2.4rem; display: grid; justify-items: center; line-height: 1.15; }
  .date b { font-size: 1.15rem; }
  .date small { color: var(--ink-soft); }
  .workouts { flex: 1; display: grid; gap: 0.4rem; }
  b.now, .now b { display: grid; place-items: center; min-width: 1.9rem; height: 1.9rem; padding: 0 0.2rem; border-radius: 1rem; background: var(--selected); color: var(--on-selected); }

  .grid { display: grid; grid-template-columns: repeat(7, 1fr); gap: 0.5rem; }
  .head { text-align: center; font-size: 0.85rem; font-weight: 700; color: var(--ink-soft); }
  .cell { display: grid; align-content: start; gap: 0.4rem; min-height: 7rem; padding: 0.35rem; border: 2px solid var(--line); border-radius: 1.1rem; }
  .grid:not(.month) .cell { min-height: 22rem; }
  .cell header { display: flex; align-items: center; justify-content: space-between; padding-left: 0.4rem; }
  .cell header span { display: flex; align-items: center; gap: 0.35rem; }
  .cell.over { border-color: var(--zone-2); background: var(--fill); }
  .other > b, .other > header, .other > header > :global(button) { color: var(--ink-soft); font-weight: 400; }
  .other > header b { font-weight: 400; }
  .small { gap: 0.15rem; }
  .pick { display: grid; justify-items: center; align-content: start; gap: 0.15rem; min-height: 3.2rem; padding: 0.3rem 0; border: 0; border-radius: 0.8rem; background: none; cursor: pointer; }
  /* Two digits fit into a seventh of a phone, also with large text. */
  .pick b { display: grid; place-items: center; height: 1.9rem; font-size: min(1rem, 6vw); }
  .pick b.now { min-width: min(1.9rem, 100%); }
  .pick[aria-pressed='true'] { background: var(--fill-pressed); }
  .dots { display: flex; justify-content: center; gap: 0.2rem; width: 100%; height: 0.4rem; }
  .dots i { flex: 0 1 0.4rem; height: 0.4rem; border-radius: 50%; background: var(--zone-2); }
  .more { display: grid; justify-content: start; }

  .field { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  select { min-height: 3rem; width: 100%; padding: 0.5rem 0.9rem; border: 0; border-radius: 0.9rem; background: var(--fill); }
</style>
