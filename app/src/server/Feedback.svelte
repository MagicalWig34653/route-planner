<script lang="ts">
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { lookForFeedback } from '../feedback/feedback.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { location } from '../ui/views.svelte';

  interface Connection { connected: boolean; address?: string; project?: { id: string; name: string } | null; projects?: { id: string; name: string }[]; broken?: boolean; unreachable?: boolean }

  const task = new Task(), choice = new Task(), removal = new Task();
  let address = $state(''), chosen = $state(''), removing = $state(false);
  /** Todolino sent the admin back without agreeing, or too late. */
  const failed = $derived(location.hash === '#failed');

  async function load() {
    const state = await api<Connection>('GET', '/api/admin/feedback');
    address = state.address ?? address;
    chosen = state.project?.id ?? '';
    await lookForFeedback();
    return state;
  }

  async function connect() {
    const { url } = await api<{ url: string }>('POST', '/api/admin/feedback/connect', { address });
    window.location.assign(url);
  }

  async function choose(reload: () => Promise<void>) {
    await api('PUT', '/api/admin/feedback/project', { id: chosen });
    await reload();
  }
</script>

<Page title="Rückmeldungen" intro="Was Leute in der App schreiben, wird je eine Karte in deinem Todolino." back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load}>
    {#snippet children(data, reload)}
      {#if failed}<Note alert>Das Verbinden hat nicht geklappt. Versuche es noch einmal und erlaube in Todolino den Zugriff.</Note>{/if}
      {#if !data.connected}
        <Note icon="chat" title="Noch nicht verbunden">Solange bietet die App keine Rückmeldung an. Gib unten die Adresse deines Todolino an. Dort erlaubst du den Zugriff und wählst das Projekt für die Karten.</Note>
      {:else if data.broken}
        <Note alert>Todolino nimmt nichts mehr an. Verbinde neu, dann kommen Rückmeldungen wieder an.</Note>
      {:else if data.unreachable}
        <Note alert>Todolino antwortet gerade nicht, Rückmeldungen kommen zurzeit nicht an. Prüfe, ob dein Todolino läuft.</Note>
        <Button onclick={reload}>Erneut prüfen</Button>
      {:else if !data.project}
        <Note icon="warning" title="Es fehlt noch das Projekt">{data.projects?.length ? 'Wähle, wohin die Karten kommen.' : 'Todolino hat kein Projekt freigegeben.'}</Note>
      {:else}
        <Note icon="check" title="Rückmeldungen sind eingeschaltet">Angemeldete Personen finden den Knopf „Rückmeldung geben“ auf der Karte und oben auf den Seiten. Karten landen im Projekt „{data.project.name}“.</Note>
      {/if}
      {#if data.connected}
        <ul><Row icon="link" title="Verbunden mit" text={data.address} /></ul>
        {#if !data.broken && (data.projects?.length ?? 0) > 1}
          <Form task={choice} look="quiet" action="Projekt sichern" submit={() => choose(reload)}>
            <Choice label="Projekt für die Karten" bind:value={chosen} options={data.projects!.map((p) => ({ value: p.id, text: p.name }))} />
          </Form>
        {/if}
      {/if}
      {#if !data.connected || data.broken}
        <Form {task} action={data.connected ? 'Neu verbinden' : 'Mit Todolino verbinden'} submit={connect}>
          <Field label="Adresse deines Todolino" type="url" placeholder="https://todo.example.org" autocapitalize="off" spellcheck="false" bind:value={address} error={task.field('address')} />
        </Form>
      {/if}
      {#if data.connected}
        <Button look="plain" onclick={() => { removal.clear(); removing = true; }}>Verbindung trennen</Button>
        <Sheet title="Verbindung trennen" bind:open={removing}>
          <p>Danach bietet die App keine Rückmeldung mehr an. Vorhandene Karten bleiben in Todolino. Den Zugriff kannst du auch dort beenden.</p>
          <Form task={removal} danger action="Verbindung trennen" submit={async () => { await api('DELETE', '/api/admin/feedback'); removing = false; await reload(); }} />
        </Sheet>
      {/if}
    {/snippet}
  </Loaded>
</Page>
