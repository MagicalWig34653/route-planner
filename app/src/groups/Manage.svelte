<script lang="ts" module>
  export type Managed = 'group' | 'invite' | 'newFolder' | 'folder' | 'removeFolder' | 'endLink' | 'remove';
</script>

<script lang="ts">
  // What leaders change: the group itself, its invitation link and its folders.
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import CopyLink from '../ui/CopyLink.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Note from '../ui/Note.svelte';
  import Row from '../ui/Row.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import { WAYS_IN, type Folder, type Group, type Joining } from './api';

  let { group, sheet = $bindable(), done }: { group: Group; sheet: Managed | null; done: () => Promise<void> } = $props();
  const TITLES: Record<Managed, string> = { group: 'Gruppe verwalten', invite: 'In die Gruppe einladen', newFolder: 'Neuer Ordner', folder: 'Ordner ändern', removeFolder: 'Ordner löschen', endLink: 'Link beenden', remove: 'Gruppe löschen' };
  const task = new Task();
  let open = $state(false), name = $state(''), description = $state(''), join = $state<Joining>('open');
  let link = $state(''), folder = $state.raw<Folder>(), folderName = $state('');
  const path = $derived(`/api/groups/${group.id}`);

  // Filled when it opens, not on every reload while somebody types.
  $effect(() => {
    if (sheet && !open) {
      ({ name, description, join } = group);
      link = '';
      task.clear();
    }
    open = sheet !== null;
  });
  const to = (next: Managed) => {
    task.clear();
    sheet = next;
  };
  const showLink = () => task.run(async () => {
    link = (await api<{ link: string }>('POST', `${path}/link`, {})).link;
    await done();
  });
  /** back: where to go on, so that what was typed there is still there. */
  async function finish(back: Managed | null = null) {
    await done();
    // Closed while it was saving: it stays closed.
    if (sheet) sheet = back;
  }
</script>

<Sheet title={TITLES[sheet ?? 'group']} bind:open={() => open, (value) => { open = value; if (!value) sheet = null; }}>
  {#if sheet === 'group'}
    <Form {task} action="Sichern" submit={async () => { await api('PATCH', path, { name, description, join }); await finish(); }}>
      <Field label="Name" maxlength={60} bind:value={name} error={task.field('name')} />
      <Field label="Beschreibung" lines={3} maxlength={500} bind:value={description} error={task.field('description')} />
      <Choice label="Wer kommt rein?" bind:value={join} options={WAYS_IN} />
    </Form>
    <h3>Ordner für Touren</h3>
    {#if group.folders?.length}
      <ul>{#each group.folders as each (each.id)}<Row icon="folder" title={each.name} onclick={() => { folder = each; folderName = each.name; to('folder'); }} />{/each}</ul>
    {/if}
    <Button icon="plus" onclick={() => { folderName = ''; to('newFolder'); }}>Neuer Ordner</Button>
    <Button look="danger" icon="trash" onclick={() => to('remove')}>Gruppe löschen</Button>
  {:else if sheet === 'invite'}
    {#if link}
      <CopyLink {link} hint="Wer ihn hat und ein Konto hier, ist gleich dabei." />
      <Button look="plain" onclick={() => to('endLink')}>Link beenden</Button>
    {:else}
      <p class="soft">Wer den Link bekommt und ein Konto hier hat, ist gleich dabei.</p>
      <Button look="main" icon="link" disabled={task.busy} onclick={showLink}>{group.has_link ? 'Einladungslink zeigen' : 'Einladungslink erstellen'}</Button>
    {/if}
  {:else if sheet === 'newFolder'}
    <Form {task} action="Anlegen" submit={async () => { await api('POST', `${path}/folders`, { name: folderName }); await finish('group'); }}>
      <Field label="Name" maxlength={60} bind:value={folderName} hint="Zum Beispiel „Sommer“" error={task.field('name')} />
    </Form>
  {:else if sheet === 'folder' && folder}
    <Form {task} action="Sichern" submit={async () => { await api('PATCH', `${path}/folders/${folder!.id}`, { name: folderName }); await finish('group'); }}>
      <Field label="Name" maxlength={60} bind:value={folderName} error={task.field('name')} />
      {#snippet after()}<Button icon="trash" disabled={task.busy} onclick={() => to('removeFolder')}>Ordner löschen</Button>{/snippet}
    </Form>
  {:else if sheet === 'removeFolder' && folder}
    <p>Der Ordner „{folder.name}“ verschwindet. Die Touren darin bleiben in der Gruppe.</p>
    <Form {task} danger action="Ordner löschen" submit={async () => { await api('DELETE', `${path}/folders/${folder!.id}`); await finish('group'); }} />
  {:else if sheet === 'endLink'}
    <p>Der Link geht dann nicht mehr. Wer schon dabei ist, bleibt in der Gruppe.</p>
    <Form {task} danger action="Link beenden" submit={async () => { await api('DELETE', `${path}/link`); link = ''; await finish(); }} />
  {:else if sheet === 'remove'}
    <p>„{group.name}“ wird für alle gelöscht, mit Ordnern und Touren. Die Routen der Einzelnen bleiben. Das lässt sich nicht rückgängig machen.</p>
    <Form {task} danger action="Gruppe löschen" submit={async () => { await api('DELETE', path); sheet = null; navigate('/groups'); }} />
  {/if}
  {#if task.message && sheet === 'invite' && !link}<Note alert>{task.message}</Note>{/if}
</Sheet>
