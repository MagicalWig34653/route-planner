<script lang="ts">
  import { api } from '../account/api';
  import { ago, day } from '../account/format';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import CopyLink from '../ui/CopyLink.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';
  import Sheet from '../ui/Sheet.svelte';

  interface User { id: number; name: string; email: string; is_admin: boolean; is_blocked: boolean; last_seen_on: string | null; has_passkey: boolean; is_you: boolean }
  interface Invitation { id: number; email: string | null; was_mailed: boolean; invited_by: string | null; expires_at: string }
  type Registration = 'invite' | 'open';

  const settings = new Task(), list = new Task(), task = new Task();
  let registration = $state<Registration>('invite'), saved = $state(false);
  let inviting = $state(false), managing = $state(false), deleting = $state(false);
  let user = $state<User>();
  let email = $state(''), link = $state(''), sentTo = $state('');

  async function load() {
    const [choice, { users }, { invitations }, mail] = await Promise.all([
      api<{ registration: Registration }>('GET', '/api/admin/settings'), api<{ users: User[] }>('GET', '/api/admin/users'),
      api<{ invitations: Invitation[] }>('GET', '/api/admin/invitations'), api<{ is_set_up: boolean }>('GET', '/api/admin/mail'),
    ]);
    registration = choice.registration;
    return { users, invitations, mails: mail.is_set_up };
  }

  async function choose(value: Registration) {
    saved = false;
    saved = await settings.run(() => api('PUT', '/api/admin/settings', { registration: value }));
    if (!saved) registration = value === 'open' ? 'invite' : 'open';
  }

  function reset() {
    task.clear();
    email = link = sentTo = '';
    deleting = false;
  }

  async function invite(reload: () => Promise<void>) {
    const answer = await api<{ sent: boolean; link?: string }>('POST', '/api/admin/invitations', { email });
    if (answer.sent) inviting = false;
    else link = answer.link!;
    await reload();
  }

  function manage(person: User) {
    reset();
    user = person;
    managing = true;
  }

  /** One of the actions for an account; closes the panel once the list shows the result. */
  const act = (reload: () => Promise<void>, work: () => Promise<unknown>) => task.run(async () => {
    await work();
    await reload();
    managing = false;
  });

  async function giveAccess() {
    const answer = await api<{ sent: boolean; link?: string }>('POST', `/api/admin/users/${user!.id}/setup-link`, {});
    if (answer.sent) sentTo = user!.email;
    else link = answer.link!;
  }

  const about = (u: User) => [u.is_blocked && 'Gesperrt', u.is_admin && 'Admin', u.is_you && 'Das bist du', u.last_seen_on ? `zuletzt da ${ago(u.last_seen_on)}` : 'noch nie da'].filter(Boolean).join(' · ');
</script>

<Page title="Konten" back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load}>
    {#snippet children(data, reload)}
      <Choice label="Wer darf ein Konto anlegen?" disabled={settings.busy} bind:value={() => registration, (value) => { registration = value; choose(value); }} options={[
        { value: 'invite', text: 'Nur mit Einladung', hint: 'Du verschickst Links' },
        { value: 'open', text: 'Offen für alle', hint: data.mails ? 'Alle können sich anmelden, die E-Mail wird bestätigt' : 'Dafür brauchst du zuerst einen Mailserver', disabled: !data.mails },
      ]} />
      {#if settings.message}<Note alert>{settings.message}</Note>{/if}
      <p class="soft status" role="status">{saved ? 'Gesichert' : ''}</p>
      <Button icon="mail" onclick={() => { reset(); inviting = true; }}>Jemanden einladen</Button>

      <Section title="Offene Einladungen">
        {#if list.message}<Note alert>{list.message}</Note>{/if}
        {#if data.invitations.length}
          <ul>
            {#each data.invitations as invitation (invitation.id)}
              <Row title={invitation.email ?? 'Link zum Weitergeben'} text="Gilt bis {day(invitation.expires_at)}{invitation.invited_by ? `, von ${invitation.invited_by}` : ''}">
                <Button disabled={list.busy} onclick={() => list.run(async () => { await api('DELETE', `/api/admin/invitations/${invitation.id}`); await reload(); })}>Zurückziehen</Button>
              </Row>
            {/each}
          </ul>
        {:else}
          <p class="soft">Keine offenen Einladungen.</p>
        {/if}
      </Section>

      <Section title="Alle Konten">
        <ul>
          {#each data.users as person (person.id)}<Row title={person.name} text={about(person)} onclick={() => manage(person)} />{/each}
        </ul>
      </Section>

      <Sheet title="Jemanden einladen" bind:open={inviting}>
        {#if link}
          <CopyLink {link} hint="Gilt 14 Tage und für ein Konto. Du siehst ihn nur jetzt." />
        {:else}
          <Form {task} submit={() => invite(reload)} action={email && data.mails ? 'Einladung schicken' : 'Link erstellen'} icon={email && data.mails ? 'mail' : 'link'}>
            {#if data.mails}
              <Field label="E-Mail" type="email" autocomplete="off" hint="Lass das Feld leer, wenn du den Link selbst weitergeben willst." bind:value={email} error={task.field('email')} />
            {:else}
              <p>Du bekommst einen Link, den du selbst weitergibst, zum Beispiel per Nachricht.</p>
            {/if}
          </Form>
        {/if}
      </Sheet>

      <Sheet title={user?.name ?? ''} bind:open={managing}>
        {#if user}
          {const at = $derived(`/api/admin/users/${user.id}`)}
          <p class="soft">{user.email}<br />{about(user)}</p>
          {#if task.message}<Note alert>{task.message}</Note>{/if}
          {#if link}
            <CopyLink {link} hint="Gilt eine Stunde. Gib ihn nur {user.name} selbst: Wer ihn öffnet, übernimmt das Konto." />
          {:else if sentTo}
            <Note icon="mail" title="Der Link ist unterwegs">An {sentTo}. Er gilt eine Stunde.</Note>
          {:else if deleting}
            <p>Das Konto von {user.name}, die gesicherten Routen, die Ausfahrten und das Training werden sofort gelöscht. Das lässt sich nicht rückgängig machen. Links für den Radcomputer gelten noch bis zu 30 Tage. Rückmeldungen und Sicherungen des Servers bleiben, bis du sie löschst.</p>
            <Button look="danger" icon="trash" disabled={task.busy} onclick={() => act(reload, () => api('DELETE', at, { confirm: true }))}>Endgültig löschen</Button>
            <Button onclick={() => (deleting = false)}>Abbrechen</Button>
          {:else}
            <Button disabled={task.busy} onclick={() => act(reload, () => api('PATCH', at, { is_admin: !user!.is_admin }))}>{user.is_admin ? 'Adminrechte entziehen' : 'Zum Admin machen'}</Button>
            {#if !user.is_you}
              <Button disabled={task.busy} onclick={() => task.run(giveAccess)}>Neuen Zugang geben</Button>
              <Button disabled={task.busy} onclick={() => act(reload, () => api('PATCH', at, { is_blocked: !user!.is_blocked }))}>{user.is_blocked ? 'Entsperren' : 'Sperren'}</Button>
              <Button icon="trash" onclick={() => (deleting = true)}>Konto löschen</Button>
            {/if}
            <p class="soft">Admins verwalten den Server und melden sich nur mit Passkey an. Einen neuen Zugang braucht, wer sich nicht mehr anmelden kann.</p>
          {/if}
        {/if}
      </Sheet>
    {/snippet}
  </Loaded>
</Page>

<style>
  .status:empty { display: none; }
</style>
