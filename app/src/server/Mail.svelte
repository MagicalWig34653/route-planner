<script lang="ts">
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Sheet from '../ui/Sheet.svelte';

  interface Settings { host: string; port: number; security: 'tls' | 'starttls' | 'none'; from: string; user: string }
  const EMPTY: Settings = { host: '', port: 587, security: 'starttls', from: '', user: '' };

  const task = new Task(), test = new Task(), removal = new Task();
  let form = $state<Settings>({ ...EMPTY }), password = $state('');
  let saved = $state(false), sentTo = $state(''), removing = $state(false);

  async function load() {
    const stored = await api<Partial<Settings> & { is_set_up: boolean; has_password: boolean }>('GET', '/api/admin/mail');
    const { is_set_up, has_password, ...rest } = stored;
    form = { ...EMPTY, ...rest };
    password = '';
    return { is_set_up, has_password };
  }

  async function save(reload: () => Promise<void>) {
    saved = false;
    sentTo = '';
    test.clear();
    await api('PUT', '/api/admin/mail', { ...form, port: Number(form.port), ...(password && { password }) });
    await reload();
    saved = true;
  }

  async function sendTest() {
    sentTo = '';
    sentTo = (await api<{ sent_to: string }>('POST', '/api/admin/mail/test', {})).sent_to;
  }
</script>

<Page title="Mails" intro="Einladungen, Codes und Links für vergessene Passwörter verschickt der Server über dein Mailkonto." back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load}>
    {#snippet children(data, reload)}
      {#if !data.is_set_up}
        <Note icon="mail" title="Noch kein Mailserver">Es geht auch ohne: Einladungen gibst du dann als Link weiter, und alle melden sich mit Passkey an.</Note>
      {/if}
      <Form {task} submit={() => save(reload)} action="Sichern">
        <Field label="Mailserver" placeholder="mail.example.org" autocapitalize="off" spellcheck="false" bind:value={form.host} error={task.field('host')} />
        <Choice label="Verschlüsselung" bind:value={form.security} options={[
          { value: 'starttls', text: 'STARTTLS', hint: 'Meist Port 587' },
          { value: 'tls', text: 'TLS', hint: 'Meist Port 465' },
          { value: 'none', text: 'Ohne', hint: 'Nur für einen Mailserver auf demselben Rechner' },
        ]} />
        <Field label="Port" inputmode="numeric" bind:value={form.port} error={task.field('port')} />
        <Field label="Absender" type="email" placeholder="planer@example.org" bind:value={form.from} error={task.field('from')} />
        <Field label="Benutzername" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={form.user} error={task.field('user')} />
        <Field label="Passwort" type="password" autocomplete="off" hint={data.has_password ? 'Ist gespeichert. Nur ausfüllen, wenn es ein neues gibt.' : undefined} bind:value={password} error={task.field('password')} />
        {#snippet after()}<p class="soft status" role="status">{saved ? 'Gesichert' : ''}</p>{/snippet}
      </Form>
      {#if data.is_set_up}
        {#if test.message}<Note alert>{test.message}</Note>{/if}
        {#if sentTo}<Note icon="check">Testmail ist unterwegs an {sentTo}.</Note>{/if}
        <Button icon="mail" disabled={test.busy || task.busy} onclick={() => test.run(sendTest)}>Testmail schicken</Button>
        <Button look="plain" onclick={() => { removal.clear(); removing = true; }}>Mailserver entfernen</Button>
        <Sheet title="Mailserver entfernen" bind:open={removing}>
          <p>Danach kommen keine Mails mehr. Einladungen gibst du dann als Link weiter.</p>
          <Form task={removal} danger action="Mailserver entfernen" submit={async () => { await api('DELETE', '/api/admin/mail'); saved = false; await reload(); removing = false; }} />
        </Sheet>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<style>
  .status:empty { display: none; }
</style>
