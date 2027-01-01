<script lang="ts">
  // One group: what outsiders see, and for members the tours and people, for leaders also what waits.
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import type { Group, Member, Tour } from './api';
  import Manage, { type Managed } from './Manage.svelte';
  import RoutePicture from '../routes/RoutePicture.svelte';
  import Propose from './Propose.svelte';
  import { figures, members } from './words';

  let { id }: { id: number } = $props();
  /** The page and what lies on top of it each keep their own trouble. */
  const task = new Task(), sheetTask = new Task();
  let name = $state('Gruppe');
  let folder = $state<number | null>(null);
  let proposing = $state(false), leaving = $state(false), chosen = $state.raw<Member>(), picking = $state(false);
  /** Removing somebody is asked once more. */
  let removing = $state(false);
  let managing = $state<Managed | null>(null);

  async function load() {
    const group = await api<Group>('GET', `/api/groups/${id}`);
    name = group.name;
    return group;
  }
  const by = (tour: Tour) => `${figures(tour)} · ${tour.is_yours ? 'von dir' : `von ${tour.by}`}`;
  const stateText = (tour: Tour) => (tour.state === 'returned' ? `Zurückgegeben: ${tour.reason}` : 'Wartet auf Freigabe');
  const act = (reload: () => Promise<void>, method: 'POST' | 'PATCH' | 'DELETE', path: string, body: unknown = {}, on = task) =>
    on.run(async () => {
      await api(method, `/api/groups/${id}${path}`, body);
      await reload();
    });
</script>

{#snippet tourRow(tour: Tour, text: string)}
  {#snippet picture()}<RoutePicture route={tour} />{/snippet}
  <Row {picture} title={tour.name} {text} href="/group#tour={tour.id}" />
{/snippet}

<Page title={name} need="account" wide back={{ path: '/groups', text: 'Gruppen' }}>
  <Loaded {load}>
    {#snippet children(group, reload)}
      {const tours = $derived(group.tours ?? [])}
      {const approved = $derived(tours.filter((tour) => tour.state === 'approved'))}
      {const shown = $derived(approved.filter((tour) => folder === null || tour.folder_id === folder))}
      {const leader = $derived(group.role === 'leader')}
      {const waiting = $derived(leader ? tours.filter((tour) => tour.state === 'proposed') : [])}
      {const own = $derived(tours.filter((tour) => tour.is_yours && (tour.state === 'returned' || (tour.state === 'proposed' && !leader))))}
      {const requests = $derived(group.requests ?? [])}

      {#if group.description}<p class="text">{group.description}</p>{/if}
      <p class="soft">{members(group.members)}{leader ? ' · du bist verantwortlich' : ''}</p>
      {#if task.message}<Note alert>{task.message}</Note>{/if}

      {#if !group.role}
        {#if group.requested}
          <Note icon="person" title="Deine Anfrage wartet">Sobald jemand Verantwortliches dich aufnimmt, siehst du die Touren.</Note>
          <Button disabled={task.busy} onclick={() => act(reload, 'POST', '/leave')}>Anfrage zurückziehen</Button>
        {:else if group.join === 'invite'}
          <Note icon="lock">Beitreten geht hier nur mit einem Einladungslink. Frag jemanden aus der Gruppe.</Note>
        {:else}
          <p class="soft">{group.join === 'open' ? 'Du bist gleich dabei.' : 'Jemand Verantwortliches nimmt dich auf.'} Wer in der Gruppe ist, sieht deinen Namen.</p>
          <Button look="main" disabled={task.busy} onclick={() => act(reload, 'POST', '/join')}>{group.join === 'open' ? 'Beitreten' : 'Anfrage senden'}</Button>
        {/if}
      {:else}
        <div class="columns">
        <div class="column">
        <Button look="main" icon="plus" onclick={() => (proposing = true)}>Tour vorschlagen</Button>

        {#if waiting.length || requests.length}
          <Section title="Wartet auf dich">
            <ul>
              {#each waiting as tour (tour.id)}{@render tourRow(tour, tour.replaces === null ? by(tour) : `Neue Fassung · ${by(tour)}`)}{/each}
              {#each requests as person (person.id)}
                <Row icon="person" title="{person.name} möchte beitreten">
                  <span class="answer">
                    <Button disabled={task.busy} onclick={() => act(reload, 'POST', `/requests/${person.id}`, { accept: true })}>Aufnehmen</Button>
                    <Button look="plain" disabled={task.busy} onclick={() => act(reload, 'POST', `/requests/${person.id}`, { accept: false })}>Ablehnen</Button>
                  </span>
                </Row>
              {/each}
            </ul>
          </Section>
        {/if}

        {#if own.length}
          <Section title="Deine Vorschläge">
            <ul>{#each own as tour (tour.id)}{@render tourRow(tour, `${figures(tour)} · ${stateText(tour)}`)}{/each}</ul>
          </Section>
        {/if}

        <Section title="Touren der Gruppe">
          {#if group.folders?.length}
            <div class="folders" role="group" aria-label="Ordner">
              <Button aria-pressed={folder === null} onclick={() => (folder = null)}>Alle</Button>
              {#each group.folders as each (each.id)}<Button icon="folder" aria-pressed={folder === each.id} onclick={() => (folder = each.id)}>{each.name}</Button>{/each}
            </div>
          {/if}
          {#if shown.length}
            <ul>{#each shown as tour (tour.id)}{@render tourRow(tour, by(tour))}{/each}</ul>
          {:else}
            <p class="soft">{approved.length ? 'In diesem Ordner liegt noch keine Tour.' : 'Noch keine Tour freigegeben. Freigegebene Touren sehen hier alle Mitglieder.'}</p>
          {/if}
        </Section>
        </div>

        <div class="column">
        <Section title="Mitglieder">
          <ul aria-label="Mitglieder">
            {#each group.people ?? [] as person (person.id)}
              <Row icon="person" title={person.is_you ? `${person.name} (du)` : person.name} text={person.role === 'leader' ? 'Verantwortlich' : undefined}
                onclick={leader && !person.is_you ? () => { sheetTask.clear(); removing = false; chosen = person; picking = true; } : undefined} />
            {/each}
          </ul>
        </Section>

        {#if leader}
          <Button icon="link" onclick={() => (managing = 'invite')}>In die Gruppe einladen</Button>
          <Button icon="pencil" onclick={() => (managing = 'group')}>Gruppe verwalten</Button>
        {/if}
        <Button look="danger" icon="leave" onclick={() => { sheetTask.clear(); leaving = true; }}>Gruppe verlassen</Button>
        </div>
        </div>
      {/if}

      <Propose group={id} bind:open={proposing} done={reload} />
      {#if leader}<Manage {group} bind:sheet={managing} done={reload} />{/if}

      <Sheet title={chosen?.name ?? ''} bind:open={picking}>
        {#if chosen}
          {const person = $derived(chosen!)}
          {#if removing}
            <p>{person.name} sieht die Touren dann nicht mehr. Offene Vorschläge von {person.name} werden gelöscht.</p>
            {#if group.has_link || group.join === 'open'}<p class="soft">{group.join === 'open' ? 'Die Gruppe nimmt jeden sofort auf.' : 'Mit dem Einladungslink geht es wieder hinein: Beende ihn unter „Gruppe verwalten“.'}</p>{/if}
            <Form task={sheetTask} danger action="Entfernen" submit={async () => { await api('DELETE', `/api/groups/${id}/members/${person.id}`); await reload(); picking = false; }} />
          {:else}
            {#if sheetTask.message}<Note alert>{sheetTask.message}</Note>{/if}
            <Button disabled={sheetTask.busy} onclick={async () => { if (await act(reload, 'PATCH', `/members/${person.id}`, { role: person.role === 'leader' ? 'member' : 'leader' }, sheetTask)) picking = false; }}>
              {person.role === 'leader' ? 'Verantwortung nehmen' : 'Verantwortung geben'}
            </Button>
            <p class="soft">Wer verantwortlich ist, gibt Touren frei, nimmt Leute auf und kann die Gruppe ändern und löschen.</p>
            <Button look="danger" icon="trash" onclick={() => { sheetTask.clear(); removing = true; }}>Aus der Gruppe entfernen</Button>
          {/if}
        {/if}
      </Sheet>

      <Sheet title="Gruppe verlassen" bind:open={leaving}>
        <p>Du siehst dann die Touren nicht mehr. Deine noch offenen Vorschläge werden gelöscht, freigegebene Touren bleiben in der Gruppe.</p>
        <Form task={sheetTask} danger icon="leave" action="Verlassen" submit={async () => {
          await api('POST', `/api/groups/${id}/leave`, {});
          leaving = false;
          navigate('/groups');
        }} />
      </Sheet>
    {/snippet}
  </Loaded>
</Page>

<style>
  .columns, .column { display: grid; gap: 1.1rem; align-content: start; min-width: 0; }
  @media (min-width: 900px) { .columns { grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); gap: 2.5rem; } }
  .text { white-space: pre-line; overflow-wrap: anywhere; }
  .folders { display: flex; flex-wrap: wrap; gap: 0.5rem; }
  /* On a phone one row that scrolls, as in the overview of routes. The padding keeps the focus ring whole. */
  @media (max-width: 759px) {
    .folders { flex-wrap: nowrap; overflow-x: auto; min-width: 0; padding: 5px; margin: -5px; scrollbar-width: none; }
    .folders > :global(button) { flex: none; white-space: nowrap; }
  }
  .folders > :global(button[aria-pressed='true']), .folders > :global(button[aria-pressed='true']:hover) { background: var(--selected); color: var(--on-selected); }
  .answer { display: flex; flex-wrap: wrap; gap: 0.4rem; margin-left: auto; }
</style>
