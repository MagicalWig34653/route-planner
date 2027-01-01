<script lang="ts">
  import { dropDraft as dropFeedback } from '../feedback/feedback.svelte';
  import { dropDraft as dropWorkout } from '../training/draft';
  import CountryCredit from '../legal/CountryCredit.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { navigate } from '../ui/views.svelte';
  import { api } from './api';
  import CodeField from './CodeField.svelte';
  import CopyLink from '../ui/CopyLink.svelte';
  import { ACCESS, type Connection } from './connections';
  import { ago, count, country, day } from './format';
  import { addPasskey } from './passkeys';
  import PasswordSetup, { type Totp } from './PasswordSetup.svelte';
  import RecoveryCodes from './RecoveryCodes.svelte';
  import { loadSession, session, signedOut, signOut } from './session.svelte';
  import { Task } from './task.svelte';

  interface Passkey { id: number; name: string; created_at: string; last_used_at: string | null }
  interface Device { id: number; device: string; country: string; last_seen_at: string; is_this_one: boolean }
  interface Security { passkeys: Passkey[]; sessions: Device[]; has_password: boolean; password_allowed: boolean }

  const TITLES = { name: 'Name ändern', email: 'E-Mail ändern', code: 'E-Mail bestätigen', passkey: 'Passkey', noPasskey: 'Passkey entfernen?', password: 'Passwort', app: 'Code aus deiner App', codes: 'Deine Ersatzcodes', newCodes: 'Neue Ersatzcodes', noPassword: 'Passwort entfernen', connect: 'KI verbinden', remove: 'Konto löschen' };

  const load = async () => {
    const [security, { connections }] = await Promise.all([
      api<Security>('GET', '/api/account/security'),
      api<{ connections: Connection[] }>('GET', '/api/connections'),
    ]);
    return { ...security, connections };
  };

  const page = new Task(), task = new Task();
  /** Which panel is open. */
  let sheet = $state<keyof typeof TITLES>('name'), open = $state(false);
  let text = $state(''), code = $state('');
  let passkey = $state<Passkey>();
  let totp = $state<Totp>();
  let codes = $state<string[]>([]);
  let flow = '';

  function show(what: keyof typeof TITLES, start = '') {
    text = start;
    code = '';
    task.clear();
    sheet = what;
    open = true;
  }

  async function finish(reload: () => Promise<void>) {
    open = false;
    await Promise.all([reload(), loadSession()]);
  }

  async function changeEmail() {
    ({ flow } = await api<{ flow: string; mail_code: boolean }>('POST', '/api/account/email', { email: text }));
    show('code', text);
  }

  async function setPassword(reload: () => Promise<void>, newApp: boolean) {
    const answer = await api<{ flow?: string; totp?: Totp }>('POST', '/api/account/password', { password: text, new_app: newApp });
    if (!answer.totp) return finish(reload);
    flow = answer.flow!;
    totp = answer.totp;
    show('app');
  }

  const showCodes = (answer: { recovery_codes: string[] }) => {
    codes = answer.recovery_codes;
    show('codes');
  };

  async function remove() {
    await api('DELETE', '/api/account', { confirm: true });
    open = false;
    dropFeedback();
    dropWorkout();
    signedOut();
    navigate('/');
  }
</script>

<Page title="Konto" need="account">
  {const me = $derived(session.me!)}
  <ul>
    <Row icon="person" title={me.user.name} text="So heißt du hier"><Button onclick={() => show('name', me.user.name)} label="Name ändern">Ändern</Button></Row>
    <Row icon="mail" title={me.user.email} text="Für Mails vom Server"><Button onclick={() => show('email')} label="E-Mail ändern">Ändern</Button></Row>
    {#if me.user.is_admin}<Row icon="server" title="Server verwalten" text="Konten, Mails, Speicher, Adresse" href="/server" />{/if}
  </ul>
  {#if page.message}<Note alert>{page.message}</Note>{/if}

  <Loaded {load}>
    {#snippet children(security, reload)}
      <Section title="Passkeys" hint="Damit meldest du dich mit Gesicht, Finger oder Gerätecode an.">
        {#if security.passkeys.length === 0}
          <Note icon="key" title="Noch kein Passkey">Mit einem Passkey brauchst du weder Passwort noch Code.</Note>
        {:else}
          <ul>
            {#each security.passkeys as key (key.id)}
              <Row icon="key" title={key.name} text={key.last_used_at ? `Zuletzt benutzt ${ago(key.last_used_at)}` : `Angelegt am ${day(key.created_at)}`}>
                <Button label="{key.name} ändern" onclick={() => { passkey = key; show('passkey', key.name); }}>Ändern</Button>
              </Row>
            {/each}
          </ul>
          {#if security.passkeys.length === 1 && me.user.is_admin}
            <Note icon="warning">Du hast nur einen Passkey. Lege noch einen auf einem zweiten Gerät an, damit du dich nicht aussperrst.</Note>
          {/if}
        {/if}
        <Button icon="key" disabled={page.busy} onclick={() => page.run(async () => { await addPasskey(); await reload(); })}>Passkey hinzufügen</Button>
      </Section>

      {#if security.password_allowed || security.has_password}
        <Section title="Passwort und App" hint="Für Geräte ohne Passkey. Zum Passwort gehört immer ein Code aus einer App.">
          {#if security.has_password}
            <ul><Row icon="lock" title="Passwort" text="Ist eingerichtet, mit App"><Button label="Passwort ändern" onclick={() => show('password')}>Ändern</Button></Row></ul>
            <Button onclick={() => show('noPassword')}>Passwort entfernen</Button>
          {:else}
            <Button icon="lock" onclick={() => show('password')}>Passwort einrichten</Button>
          {/if}
        </Section>
      {/if}

      {#if !me.user.is_admin}
        <Section title="Ersatzcodes" hint={security.has_password ? 'Sie ersetzen den Code aus der App, wenn sie weg ist. Dein Passwort brauchst du trotzdem.' : 'Damit kommst du hinein, wenn alle deine Passkeys weg sind.'}>
          <p>{me.recovery_codes_left ? `${count(me.recovery_codes_left, 'Code ist', 'Codes sind')} noch gültig.` : 'Du hast keine Ersatzcodes mehr.'}</p>
          <Button onclick={() => show('newCodes')}>Neue Ersatzcodes</Button>
        </Section>
      {/if}

      <Section title="Angemeldete Geräte">
        <ul>
          {#each security.sessions as device (device.id)}
            <Row icon="device" title={device.device} text="{device.is_this_one ? 'Dieses Gerät' : `Zuletzt ${ago(device.last_seen_at)}`} · {country(device.country)}">
              {#if !device.is_this_one}<Button label="{device.device} abmelden" disabled={page.busy} onclick={() => page.run(async () => { await api('DELETE', `/api/account/sessions/${device.id}`); await reload(); })}>Abmelden</Button>{/if}
            </Row>
          {/each}
        </ul>
        <CountryCredit />
        {#if security.sessions.length > 1}
          <Button disabled={page.busy} onclick={() => page.run(async () => { await api('POST', '/api/account/sessions/end-others', {}); await reload(); })}>Alle anderen abmelden</Button>
        {/if}
      </Section>

      <Section title="Verbundene KI" hint="Claude, ChatGPT und andere können deine Routen und dein Training nachschlagen und ändern, wenn du sie lässt.">
        {#if security.connections.length}
          <ul>
            {#each security.connections as connection (connection.id)}
              <Row icon="spark" title={connection.name} text="{ACCESS[connection.access].may} · {connection.last_used_at ? `Zuletzt ${ago(connection.last_used_at)}` : 'Noch nicht benutzt'}">
                <Button label="{connection.name} trennen" disabled={page.busy} onclick={() => page.run(async () => { await api('DELETE', `/api/connections/${connection.id}`); await reload(); })}>Trennen</Button>
              </Row>
            {/each}
          </ul>
        {/if}
        <Button icon="spark" onclick={() => show('connect')}>KI verbinden</Button>
      </Section>

      <Section title="Routen und Training mitnehmen" hint="Alle eigenen Routen als GPX-Dateien in ihren Ordnern, dazu dein Training, Name, E-Mail und Anmeldedatum.">
        <Button icon="download" onclick={() => window.location.assign('/api/account/export')}>Routen und Training herunterladen</Button>
      </Section>

      <div class="end">
        <Button disabled={page.busy} onclick={() => page.run(signOut)}>Abmelden</Button>
        <Button look="plain" onclick={() => show('remove')}>Konto löschen</Button>
      </div>

      <Sheet title={sheet === 'password' && security.has_password ? 'Passwort ändern' : TITLES[sheet]} bind:open>
        {#if sheet === 'name'}
          <Form {task} action="Sichern" submit={async () => { await api('PATCH', '/api/account', { name: text }); await finish(reload); }}>
            <Field label="Name" autocomplete="name" bind:value={text} error={task.field('name')} />
          </Form>
        {:else if sheet === 'email'}
          <p>Bisher: {me.user.email}</p>
          <Form {task} action="Code schicken" icon="mail" submit={changeEmail}>
            <Field label="Neue E-Mail" type="email" autocomplete="email" bind:value={text} error={task.field('email')} />
          </Form>
        {:else if sheet === 'code'}
          <Note icon="mail" title={text}>Dorthin haben wir gerade einen Code geschickt.</Note>
          <Form {task} action="Code bestätigen" submit={async () => { await api('POST', '/api/account/email/confirm', { flow, code }); await finish(reload); }}>
            <CodeField label="Code aus der Mail" bind:value={code} error={task.field('code')} />
          </Form>
        {:else if sheet === 'passkey' && passkey}
          {const at = $derived(`/api/account/passkeys/${passkey.id}`)}
          <Form {task} action="Sichern" submit={async () => { await api('PATCH', at, { name: text }); await finish(reload); }}>
            <Field label="Name" hint="Woran du ihn erkennst, zum Beispiel „Handy“" bind:value={text} error={task.field('name')} />
            {#snippet after()}
              <Button icon="trash" disabled={task.busy} onclick={() => show('noPasskey')}>Passkey entfernen</Button>
            {/snippet}
          </Form>
          <p class="soft">Angelegt am {day(passkey.created_at)}.</p>
        {:else if sheet === 'noPasskey' && passkey}
          {const at = $derived(`/api/account/passkeys/${passkey.id}`)}
          <p>Mit „{passkey.name}“ kannst du dich danach nicht mehr anmelden. Auf deinem Gerät löschst du ihn selbst.</p>
          <Form {task} danger action="Passkey entfernen" submit={async () => { await api('DELETE', at); await finish(reload); }} />
        {:else if sheet === 'password'}
          <Form {task} action={security.has_password ? 'Sichern' : 'Passwort festlegen'} submit={() => setPassword(reload, false)}>
            <Field label="Neues Passwort" type="password" autocomplete="new-password" hint="Mindestens 12 Zeichen. Ein kurzer Satz lässt sich gut merken." bind:value={text} error={task.field('password')} />
            {#snippet after()}
              {#if security.has_password}<Button disabled={task.busy} onclick={() => task.run(() => setPassword(reload, true))}>Sichern und App neu einrichten</Button>{/if}
            {/snippet}
          </Form>
          <p class="soft">Alle anderen Geräte werden dabei abgemeldet.</p>
        {:else if sheet === 'app' && totp}
          <PasswordSetup {totp} confirm={async (code) => { showCodes(await api('POST', '/api/account/password/confirm', { flow, code })); await reload(); }} />
        {:else if sheet === 'noPassword'}
          <p>Danach meldest du dich nur noch mit Passkey an.</p>
          <Form {task} danger action="Passwort entfernen" submit={async () => { await api('DELETE', '/api/account/password'); await finish(reload); }} />
        {:else if sheet === 'newCodes'}
          <p>Die bisherigen Codes gelten danach nicht mehr.</p>
          <Form {task} action="Neue erstellen" submit={async () => showCodes(await api('POST', '/api/account/recovery-codes', {}))} />
        {:else if sheet === 'codes'}
          <RecoveryCodes {codes} onkept={() => finish(reload)} />
        {:else if sheet === 'connect'}
          <p>Trage diesen Link in den Einstellungen deiner KI als neuen Konnektor ein. Danach öffnet sich diese App, und du entscheidest, was die KI darf.</p>
          <CopyLink link="{window.location.origin}/mcp" hint="Er enthält nichts Geheimes. Ohne deine Zustimmung kommt niemand hinein." />
        {:else if sheet === 'remove'}
          <p>Dein Konto, deine gesicherten Routen, deine Ausfahrten und dein Training werden sofort gelöscht. Das lässt sich nicht rückgängig machen. Links für den Radcomputer gelten noch bis zu 30 Tage. Rückmeldungen und Sicherungen des Servers bleiben, bis der Betreiber sie löscht.</p>
          <Form {task} danger action="Endgültig löschen" submit={remove} />
        {/if}
      </Sheet>
    {/snippet}
  </Loaded>
</Page>

<style>
  .end { display: grid; gap: 0.6rem; padding-top: 0.6rem; }
</style>
