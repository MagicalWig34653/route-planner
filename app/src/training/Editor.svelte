<script lang="ts">
  // Putting a workout together from steps.
  import { ApiError } from '../account/api';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { newId } from '../planner/plan';
  import { navigate } from '../ui/views.svelte';
  import { addWorkout, changeWorkout, loadWorkout } from './api';
  import { isBehind } from '../routes/kept.svelte';
  import { calendar, undoAdding } from './calendar.svelte';
  import { draftOf, dropDraft, keepDraft, type Draft } from './draft';
  import { blankStep, fromParts, newKey, partTotals, shortDay, timeText, toParts, today, ZONES } from './plan';
  import Shape from './Shape.svelte';
  import StepFields from './StepFields.svelte';

  /** id: which one is changed. Without: a new one on a day, or without a day a template. */
  let { id, day }: { id: number | null; day: string | null } = $props();
  // svelte-ignore state_referenced_locally: each workout has a form of its own
  const of = id ? `id=${id}` : day ? 'new' : 'template', isTemplate = !id && !day;
  const task = new Task(), notesId = $props.id();
  let restored = $state(false), outdated = $state(false), form = $state<Draft | null>(null);
  /** What the form began with, to tell whether something was written. */
  let before = '';

  const content = ({ name, notes, day, parts }: Draft) => JSON.stringify([name, notes, day, toParts(parts)]);
  async function start(): Promise<Draft> {
    if (!id) return { name: '', notes: '', day: day ?? '', parts: [{ key: newKey(), steps: [blankStep(60, 2)] }], request: newId() };
    const { name, notes, steps, version } = await loadWorkout(id);
    return { name, notes, day: '', parts: fromParts(steps), version, request: newId() };
  }
  async function load() {
    const fresh = await start();
    before = content(fresh);
    const found = draftOf(of, day);
    restored = !!found;
    form = found ?? fresh;
    return true;
  }
  $effect(() => {
    if (form && content(form) !== before) keepDraft(of, day, $state.snapshot(form));
  });
  async function discard() {
    dropDraft();
    form = await start();
    before = content(form);
    restored = outdated = false;
    task.clear();
  }

  const parts = $derived(form ? toParts(form.parts) : []);
  const totals = $derived(partTotals(parts));
  function moved<Item>(list: Item[], i: number, by: number) {
    const next = list.slice();
    next.splice(i + by, 0, ...next.splice(i, 1));
    return next;
  }
  const away = $derived(id ? { path: `/training/workout#id=${id}`, text: 'Training' } : { path: '/training', text: isTemplate ? 'Vorlagen' : 'Training' });

  async function save() {
    const { name, notes, day, version, request } = form!;
    if (!name.trim()) throw new ApiError('Gib dem Training einen Namen.', 'invalid', 400, 'name');
    if (!id && !isTemplate && !day) throw new ApiError('Wähle einen Tag.', 'invalid', 400, 'day');
    if (id) {
      try {
        await changeWorkout(id, { version, name, notes, steps: parts });
      } catch (error) {
        if (!isBehind(error)) throw error;
        const now = await loadWorkout(id);
        // Saved before, only the answer did not arrive.
        const isSaved = JSON.stringify([now.name, now.notes, now.steps]) === JSON.stringify([name.trim(), notes.trim(), parts]);
        if (!isSaved) {
          // Somebody who still wants their own saves once more, now knowing about the other one.
          form!.version = now.version;
          outdated = true;
          return;
        }
      }
    } else {
      const made = await addWorkout({ day: isTemplate ? null : day, name, notes, steps: parts }, request);
      // Added before without an answer; it may have been changed in the form since.
      if (made.again) await changeWorkout(made.id, { version: (await loadWorkout(made.id)).version, name, notes, steps: parts, ...(!isTemplate && { day }) });
      if (isTemplate) calendar.tell(`Die Vorlage „${name.trim()}“ ist gesichert.`);
      else calendar.tell(`„${name.trim()}“ steht jetzt am ${shortDay(day)}.`, undoAdding([made.id]), day);
    }
    form = null;
    dropDraft();
    navigate(away.path);
  }
</script>

<Page title={id ? 'Bearbeiten' : isTemplate ? 'Neue Vorlage' : 'Neues Training'} need="account" back={away}>
  <Loaded {load}>
    {#snippet children()}
      {#if form}
        {#if restored}<Note icon="pencil" title="Dein Entwurf ist noch da"><p>Du hattest ihn noch nicht gesichert.</p><Button disabled={task.busy} onclick={() => task.run(discard)}>Entwurf verwerfen</Button></Note>{/if}
        {#if outdated}<Note alert title="Woanders geändert"><p>Dieses Training wurde inzwischen auf einem anderen Gerät oder von einer KI geändert. Sicherst du noch einmal, gilt deine Fassung.</p><Button disabled={task.busy} onclick={() => task.run(discard)}>Die andere Fassung nehmen</Button></Note>{/if}
        <Form {task} action={id ? 'Änderungen sichern' : isTemplate ? 'Vorlage sichern' : 'Einplanen'} submit={save}>
          <Field label="Name" placeholder="Zum Beispiel Kurze Berge" maxlength={100} bind:value={form.name} error={task.field('name')} />
          {#if !id && !isTemplate}<Field label="Tag" type="date" bind:value={form.day} error={task.field('day')} hint={form.day === today() ? 'Heute' : undefined} />{/if}

          <h2>Schritte</h2>
          {#if parts.length}
            <div class="preview"><Shape steps={parts} large /><p role="status">{timeText(totals.seconds)}, Belastung {totals.load}</p></div>
          {/if}
          <ol>
            {#each form.parts as part, i (part.key)}
              {const move = (by: number) => (form!.parts = moved(form!.parts, i, by))}
              {const remove = () => (form!.parts = form!.parts.filter(({ key }) => key !== part.key))}
              <li>
                {#if part.times === undefined}
                  <StepFields bind:step={part.steps[0]} name="Schritt {i + 1}" first={i === 0} last={i === form.parts.length - 1} onmove={move} onremove={remove} />
                {:else}
                  <div class="group" role="group" aria-label="Wiederholung {i + 1}">
                    <div class="top">
                      <label><input type="number" inputmode="numeric" min={2} max={50} bind:value={part.times} /> <span>-mal</span></label>
                      <span class="tools">
                        <Button look="plain" icon="up" label="Wiederholung {i + 1} nach oben" disabled={i === 0} onclick={() => move(-1)} />
                        <Button look="plain" icon="down" label="Wiederholung {i + 1} nach unten" disabled={i === form.parts.length - 1} onclick={() => move(1)} />
                        <Button look="plain" icon="trash" label="Wiederholung {i + 1} entfernen" onclick={remove} />
                      </span>
                    </div>
                    {#each part.steps as step, k (step.key)}
                      <StepFields bind:step={part.steps[k]} name="Schritt {i + 1}.{k + 1}" first={k === 0} last={k === part.steps.length - 1} onmove={(by) => (part.steps = moved(part.steps, k, by))} onremove={part.steps.length > 1 ? () => (part.steps = part.steps.filter(({ key }) => key !== step.key)) : undefined} />
                    {/each}
                    <Button icon="plus" disabled={part.steps.length >= 10} onclick={() => part.steps.push(blankStep(5, 1))}>Schritt in der Wiederholung</Button>
                  </div>
                {/if}
              </li>
            {/each}
          </ol>
          <div class="add">
            <Button icon="plus" disabled={form.parts.length >= 50} onclick={() => form!.parts.push({ key: newKey(), steps: [blankStep()] })}>Schritt</Button>
            <Button icon="loop" disabled={form.parts.length >= 50} onclick={() => form!.parts.push({ key: newKey(), times: 3, steps: [blankStep(8, 4, 'Zügig'), blankStep(4, 1, 'Erholen')] })}>Wiederholung</Button>
          </div>
          <details>
            <summary>Was bedeuten die Bereiche?</summary>
            <dl>{#each ZONES as { zone, text, hint } (zone)}<div><dt><i style:background="var(--zone-{zone})"></i>{zone} · {text}</dt><dd class="soft">{hint}</dd></div>{/each}</dl>
          </details>

          <div class="notes">
            <label for={notesId}>Notiz</label>
            <textarea id={notesId} rows="3" maxlength={2000} bind:value={form.notes} aria-describedby={task.field('notes') ? `${notesId}-error` : undefined}></textarea>
            {#if task.field('notes')}<p id="{notesId}-error" class="error">{task.field('notes')}</p>{/if}
          </div>
        </Form>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<style>
  h2 { font-size: 1.15rem; padding-top: 0.4rem; }
  .preview { display: grid; gap: 0.4rem; }
  .preview p { font-weight: 700; }
  ol { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.6rem; }
  .group { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.5rem; padding: 0.5rem; border-radius: 1.3rem; background: var(--fill); }
  .top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem; }
  .top label { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem; font-weight: 700; }
  .top input { width: 4rem; min-height: 2.85rem; padding: 0.4rem 0.6rem; border: 0; border-radius: 0.8rem; background: var(--surface); }
  .tools { display: flex; flex-wrap: wrap; margin-left: auto; }
  .group > :global(button) { background: var(--surface); }
  .add { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .add > :global(button) { flex: 1 1 auto; }
  summary { min-height: var(--tap); display: flex; align-items: center; font-weight: 700; cursor: pointer; text-decoration: underline; text-underline-offset: 0.2em; }
  dl { display: grid; gap: 0.6rem; }
  dt { display: flex; align-items: center; gap: 0.5rem; font-weight: 700; }
  dt i { width: 0.8rem; height: 0.8rem; border-radius: 0.25rem; }
  dd { padding-left: 1.3rem; }
  .notes { display: grid; gap: 0.35rem; }
  .notes label { font-weight: 700; font-size: 0.92rem; }
  textarea { width: 100%; padding: 0.7rem 0.9rem; border: 0; border-radius: 0.9rem; background: var(--fill); resize: vertical; }
  .error { color: var(--accent-text); font-size: 0.9rem; font-weight: 700; }
</style>
