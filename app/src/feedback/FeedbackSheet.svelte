<script lang="ts">
  import { api } from '../account/api';
  import { askToSignIn, session } from '../account/session.svelte';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import Switch from '../ui/Switch.svelte';
  import { dropDraft, feedback, keepDraft, preview, surroundings } from './feedback.svelte';

  const task = new Task(), id = $props.id();
  let sent = $state(false);
  // Every opening starts afresh; only the draft stays.
  $effect(() => { if (feedback.open) { sent = false; task.clear(); } });

  // Sent exactly as shown, also if the phone was turned in between.
  let at = surroundings();
  const load = () => preview((at = surroundings()));

  async function send() {
    await api('POST', '/api/feedback', { message: feedback.draft, ...at, device: feedback.withDevice });
    dropDraft();
    sent = true;
  }
</script>

<Sheet title="Rückmeldung" bind:open={feedback.open}>
  {#if sent}
    <Note icon="check" title="Angekommen. Danke!">Deine Rückmeldung liegt jetzt bei den Leuten, die diesen Server betreiben.</Note>
    <Button look="main" onclick={() => (feedback.open = false)}>Fertig</Button>
  {:else if !session.me}
    <Note icon="person" title="Du bist nicht mehr angemeldet">Dein Text ist gemerkt. Melde dich an und sende ihn dann ab.</Note>
    <Button look="main" onclick={() => { feedback.open = false; askToSignIn(); }}>Anmelden</Button>
  {:else}
    <Loaded {load}>
      {#snippet children(shown)}
        <Form {task} submit={send} action="Rückmeldung senden">
          <div class="field">
            <label for={id}>Was möchtest du sagen?</label>
            <textarea {id} rows="4" maxlength="4000" bind:value={feedback.draft} oninput={() => { keepDraft(session.me?.user.email); if (task.field('message')) task.clear(); }} placeholder="Was fehlt, was stört, was gefällt dir?" aria-invalid={task.field('message') ? 'true' : undefined} aria-describedby={task.field('message') ? `${id}-error` : undefined}></textarea>
            {#if task.field('message')}<p id="{id}-error" class="error">{task.field('message')}</p>{/if}
          </div>
          <section aria-labelledby="{id}-along">
            <h3 id="{id}-along">Das wird mitgeschickt</h3>
            <dl>
              {#each feedback.withDevice ? [...shown.basic, ...shown.device] : shown.basic as line (line.label)}
                <div><dt>{line.label}</dt><dd>{line.value}</dd></div>
              {/each}
            </dl>
            <Switch label="Angaben zum Gerät mitschicken" checked={feedback.withDevice} onchange={(on) => (feedback.withDevice = on)} />
            <p class="soft">Orte und Trainingsdaten schickt die App nie von selbst mit. Was du selbst schreibst, kommt so an.</p>
            <p class="soft">Deine Rückmeldung wird als Karte im Aufgabenprogramm des Betreibers gespeichert. Dort können auch KI-Programme sie lesen. Sie bleibt dort, auch wenn du dein Konto löschst, bis der Betreiber sie entfernt.</p>
          </section>
        </Form>
      {/snippet}
    </Loaded>
  {/if}
</Sheet>

<style>
  .field, section { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  textarea { width: 100%; min-height: 6.5rem; resize: vertical; padding: 0.7rem 0.9rem; border: 2px solid transparent; border-radius: 0.9rem; background: var(--fill); }
  textarea[aria-invalid] { border-color: var(--accent-text); }
  .error { color: var(--accent-text); font-size: 0.9rem; font-weight: 700; }
  h3 { font-size: 1rem; }
  dl { margin: 0; }
  dl div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0 1rem; padding: 0.35rem 0; border-bottom: 1px solid var(--line); }
  dt { color: var(--ink-soft); }
  dd { margin: 0; font-weight: 700; overflow-wrap: anywhere; }
  p.soft { font-size: 0.9rem; }
</style>
