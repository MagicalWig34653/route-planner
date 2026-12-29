<script lang="ts">
  // What one can do with others and the route on the map: ride it together, or plan it together.
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import type { Planner } from '../planner/planner.svelte';
  import { copyOf, loadShelf, setShared, type Shelf } from '../routes/kept.svelte';
  import Button from '../ui/Button.svelte';
  import CopyLink from '../ui/CopyLink.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import RideForm from './RideForm.svelte';

  let { planner, open = $bindable(false) }: { planner: Planner; open?: boolean } = $props();
  let step = $state<'choose' | 'ride' | 'plan'>('choose'), link = $state('');
  const task = new Task();
  const copy = $derived(open ? copyOf(planner.plan) : null);
  $effect(() => { if (!open) { step = 'choose'; link = ''; task.clear(); } });

  const owner = async () => {
    const shelf: Shelf = await loadShelf();
    return shelf.routes.find((route) => route.id === copy?.id);
  };
  const share = () => task.run(async () => {
    ({ link } = await api<{ link: string }>('POST', `/api/routes/${copy!.id}/share`, {}));
    setShared(true, planner.plan);
  });
</script>

<Sheet title={step === 'ride' ? 'Zur Ausfahrt einladen' : step === 'plan' ? 'Zusammen planen' : 'Einladen'} bind:open>
  {#if !copy}
    <p>Sichere die Route zuerst, dann kannst du andere einladen.</p>
  {:else if step === 'choose'}
    <Loaded load={owner}>
      {#snippet children(route)}
        {#if route?.shared_by}
          <p>{route.shared_by} hat diese Route geteilt. Ihr plant sie zusammen.</p>
          {#if task.message}<Note alert>{task.message}</Note>{/if}
          <Button look="danger" disabled={task.busy} onclick={() => task.run(async () => { await api('POST', '/api/together/leave', { id: copy!.id }); setShared(false, planner.plan); open = false; })}>Nicht mehr mitplanen</Button>
        {:else}
          <Button look="main" icon="person" onclick={() => (step = 'ride')}>Zur Ausfahrt einladen</Button>
          <p class="soft">Die anderen brauchen kein Konto. Jeder bekommt einen Treffpunkt, ohne seine Adresse zu verraten.</p>
          <Button icon="pencil" onclick={() => { step = 'plan'; if (route?.shared_with.length) void share(); }}>Zusammen planen</Button>
          <p class="soft">{route?.shared_with.length ? `Es plant mit: ${route.shared_with.join(', ')}.` : 'Jemand mit Konto ändert die Strecke mit dir, gleichzeitig.'}</p>
        {/if}
      {/snippet}
    </Loaded>
  {:else if step === 'ride'}
    <RideForm routeId={copy.id} suggested={planner.plan.name} />
  {:else}
    {#if task.message}<Note alert>{task.message}</Note>{/if}
    <Note icon="warning">Wer den Link öffnet, braucht ein Konto. Danach sieht die Person die ganze Strecke mit Start und Ziel und kann sie ändern.</Note>
    {#if link}
      <CopyLink {link} hint="Schick ihn nur Leuten, denen du deinen Start zeigen willst." />
      <Button look="danger" disabled={task.busy} onclick={() => task.run(async () => { await api('DELETE', `/api/routes/${copy!.id}/share`); setShared(false, planner.plan); open = false; })}>Gemeinsames Planen beenden</Button>
    {:else}
      <Button look="main" icon="link" disabled={task.busy} onclick={share}>Link zum Mitplanen erzeugen</Button>
    {/if}
  {/if}
</Sheet>
