<script lang="ts">
  // All groups: the own ones and the ones to join.
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Icon from '../ui/Icon.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import { WAYS_IN, type Groups, type Joining } from './api';
  import { members } from './words';

  const task = new Task();
  /** From this many on, there is a field to search them. */
  const SEARCHED_FROM = 6;
  let wanted = $state('');
  const found = <T extends { name: string }>(groups: T[]) => groups.filter((group) => group.name.toLocaleLowerCase('de').includes(wanted.trim().toLocaleLowerCase('de')));
  let open = $state(false), name = $state(''), description = $state(''), join = $state<Joining>('request');

  function make() {
    name = description = '';
    join = 'request';
    task.clear();
    open = true;
  }
</script>

<Page title="Gruppen" need="account" back={{ path: '/routes', text: 'Deine Routen' }} intro="Zusammen fahren: Touren vorschlagen und sammeln.">
  {#snippet actions()}<Button look="main" icon="plus" onclick={make}>Neue Gruppe</Button>{/snippet}
  <Loaded load={() => api<Groups>('GET', '/api/groups')}>
    {#snippet children({ mine: own, others: rest })}
      {const mine = $derived(found(own))}
      {const others = $derived(found(rest))}
      {#if own.length + rest.length >= SEARCHED_FROM}
        <label class="search"><Icon name="search" /><input type="search" placeholder="Gruppe" aria-label="Gruppe suchen" bind:value={wanted} /></label>
        {#if !mine.length && !others.length}<Note icon="search" title="Nichts gefunden">Keine Gruppe heißt so.</Note>{/if}
      {/if}
      {#if !own.length && !rest.length}
        <Note icon="group" title="Noch keine Gruppe">Lege eine an und lade die anderen ein. Du bist dann verantwortlich und gibst ihre Touren frei.</Note>
      {/if}
      {#if mine.length}
        <Section title="Deine Gruppen">
          <ul>{#each mine as group (group.id)}<Row icon="group" title={group.name} href="/group#id={group.id}"
            text={[members(group.members), ...(group.role === 'leader' ? ['du bist verantwortlich'] : []), ...(group.waiting ? [`${group.waiting} wartet auf dich`] : [])].join(' · ')} />{/each}</ul>
        </Section>
      {/if}
      {#if others.length}
        <Section title="Andere Gruppen">
          <ul>{#each others as group (group.id)}<Row icon="group" title={group.name} href="/group#id={group.id}" text={`${members(group.members)}${group.requested ? ' · angefragt' : ''}`} />{/each}</ul>
        </Section>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<Sheet title="Neue Gruppe" bind:open>
  <Form {task} action="Gruppe anlegen" submit={async () => {
    const { id } = await api<{ id: number }>('POST', '/api/groups', { name, description, join });
    open = false;
    navigate(`/group#id=${id}`);
  }}>
    <Field label="Name" maxlength={60} bind:value={name} error={task.field('name')} />
    <Field label="Beschreibung" lines={3} maxlength={500} bind:value={description} hint={join === 'invite' ? 'Sehen nur die, die deinen Link öffnen, auch den Namen.' : 'Sehen alle, die hier ein Konto haben, auch der Name.'} error={task.field('description')} />
    <Choice label="Wer kommt rein?" bind:value={join} options={WAYS_IN} />
  </Form>
</Sheet>

<style>
  .search { display: flex; align-items: center; gap: 0.6rem; min-height: 3rem; padding: 0 1rem; border-radius: var(--radius-pill); background: var(--fill); }
  .search:focus-within { outline: 3px solid var(--focus); outline-offset: 2px; }
  .search input { flex: 1; min-width: 0; min-height: 3rem; border: 0; background: none; outline: none; }
  .search input::placeholder { color: var(--ink-soft); opacity: 1; }
</style>
