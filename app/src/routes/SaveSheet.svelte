<script lang="ts">
  // Saves the plan on the map: at once if it is already kept, otherwise it asks for a name and a folder.
  import { ApiError } from '../account/api';
  import { session } from '../account/session.svelte';
  import { Task } from '../account/task.svelte';
  import type { Planner } from '../planner/planner.svelte';
  import { suggestedName } from '../planner/words';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import FolderField from './FolderField.svelte';
  import { copyOf, forgetCopy, isBehind, isGone, loadShelf, openRoute, save, type Shelf } from './kept.svelte';

  let { planner }: { planner: Planner } = $props();
  let open = $state(false), behind = $state(false);
  let name = $state(''), folder = $state<number | null>(null);
  const task = new Task();

  export const isBusy = () => task.busy;

  function ask() {
    name = planner.plan.name || suggestedName(planner);
    folder = null;
    behind = false;
    task.clear();
    open = true;
  }

  export async function start() {
    if (!session.me || !copyOf(planner.plan)) return ask();
    await task.run(async () => {
      try {
        await save(planner);
      } catch (error) {
        // Planned together, the newer state is merged in by itself in a moment.
        if (isBehind(error) && copyOf(planner.plan)?.shared) return;
        if (isGone(error)) forgetCopy();
        ask();
        behind = isBehind(error);
        if (!behind && !isGone(error)) throw error;
      }
    });
  }

  async function keep() {
    if (!name.trim()) throw new ApiError('Gib der Route einen Namen.', 'invalid', 400, 'name');
    planner.rename(name.trim());
    await save(planner, folder);
    open = false;
  }
</script>

<Sheet title={behind ? 'Woanders geändert' : 'Route sichern'} bind:open>
  {#if !session.me}
    <p>Mit einem Konto findest du deine Routen auf jedem Gerät wieder. Deine Strecke bleibt hier, bis du zurück bist.</p>
    <Button look="main" onclick={() => { open = false; navigate('/login'); }}>Anmelden</Button>
  {:else}
    {#if behind}
      <Note icon="warning">Diese Route wurde auf einem anderen Gerät geändert. Sichere deinen Stand als eigene Route, oder hole den anderen auf die Karte.</Note>
    {/if}
    <Loaded load={loadShelf}>
      {#snippet children(shelf: Shelf)}
        <Form {task} action={behind ? 'Als eigene Route sichern' : 'Sichern'} submit={keep}>
          <Field label="Name" maxlength={100} bind:value={name} error={task.field('name')} />
          <FolderField folders={shelf.folders} bind:value={folder} />
          {#snippet after()}
            {#if behind}<Button disabled={task.busy} onclick={() => task.run(async () => { await openRoute(copyOf(planner.plan)!.id); open = false; })}>Anderen Stand öffnen</Button>{/if}
          {/snippet}
        </Form>
      {/snippet}
    </Loaded>
  {/if}
</Sheet>
