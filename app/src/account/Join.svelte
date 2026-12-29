<script lang="ts">
  // Behind a link from an invitation, a registration, the server's command line, or for a new way into an account.
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { api, ApiError } from './api';
  import CodeField from './CodeField.svelte';
  import { addPasskey, createPasskey } from './passkeys';
  import PasswordSetup, { type Totp } from './PasswordSetup.svelte';
  import RecoveryCodes from './RecoveryCodes.svelte';
  import { signedIn } from './session.svelte';
  import { Task } from './task.svelte';

  interface Link { kind: 'first_admin' | 'invite' | 'registration' | 'setup'; invited_by: string | null; email: string | null; name: string | null; password_allowed: boolean }

  const token = window.location.hash.slice(1);
  const task = new Task();
  let step = $state<'form' | 'mail' | 'login' | 'app' | 'codes' | 'second'>('form');
  let link = $state<Link>();
  let name = $state(''), email = $state(''), password = $state(''), code = $state('');
  let how = $state<'passkey' | 'password'>('passkey');
  let codes = $state<string[]>([]);
  let totp = $state<Totp>();
  let flow = '';

  const title = $derived.by(() => {
    if (step === 'mail') return 'E-Mail bestätigen';
    if (step === 'app') return 'Code aus deiner App';
    if (step === 'codes') return 'Deine Ersatzcodes';
    if (step === 'second') return 'Fast fertig';
    return link?.kind === 'first_admin' ? 'Willkommen auf deinem Server' : link?.kind === 'setup' ? 'Anmeldung einrichten' : 'Konto anlegen';
  });
  const intro = $derived.by(() => {
    if (step !== 'form') return undefined;
    if (link?.kind === 'first_admin') return 'Leg das erste Konto an. Es verwaltet den Server.';
    if (link?.kind === 'setup') return `Für das Konto von ${link.name}. Deine bisherigen Passkeys und dein bisheriges Passwort gelten danach nicht mehr.`;
    return link?.invited_by ? `${link.invited_by} hat dich eingeladen.` : undefined;
  });

  async function check() {
    try {
      link = await api<Link>('POST', '/api/links/check', { token });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) throw new ApiError('Dieser Link gilt nicht mehr. Bitte die Person, von der du ihn hast, um einen neuen.', 'not_found', 404);
      throw error;
    }
    email = link.email ?? '';
    return link;
  }

  async function start() {
    const started = await api<{ flow: string; mail_code: boolean }>('POST', '/api/register/start', { token, name, email });
    flow = started.flow;
    if (started.mail_code) step = 'mail';
    else await login();
  }

  /** From here on name and address are settled; a failed passkey can simply be tried again. */
  async function login() {
    if (how === 'password') {
      ({ totp } = await api<{ totp: Totp }>('POST', '/api/register/password', { flow, password }));
      step = 'app';
      return;
    }
    try {
      const { options } = await api<{ options: { publicKey: object } }>('POST', '/api/register/passkey/options', { flow });
      await arrived(await api('POST', '/api/register/passkey', { flow, credential: await createPasskey(options) }));
    } catch (error) {
      step = 'login';
      throw error;
    }
  }

  async function arrived({ recovery_codes }: { recovery_codes?: string[] | null }) {
    codes = recovery_codes ?? [];
    step = codes.length ? 'codes' : 'second';
  }
</script>

<Page {title} {intro}>
  {#if step === 'form'}
    <Loaded load={check}>
      {#snippet children(link)}
        <Form {task} submit={start} icon={how === 'passkey' ? 'key' : undefined} action={link.kind === 'first_admin' ? 'Passkey anlegen' : link.kind === 'setup' ? how === 'passkey' ? 'Passkey anlegen' : 'Passwort festlegen' : 'Konto anlegen'}>
          {#if link.kind !== 'setup'}
            <Field label="Name" autocomplete="name" hint="So sehen dich andere in Gruppen." bind:value={name} error={task.field('name')} />
            <Field label="E-Mail" type="email" autocomplete="email" bind:value={email} error={task.field('email')} readonly={link.kind === 'registration'} />
          {/if}
          {#if link.password_allowed}
            <Choice label="Wie willst du dich anmelden?" bind:value={how} options={[
              { value: 'passkey', text: 'Mit Passkey', hint: 'Gesicht, Finger oder Gerätecode. Empfohlen' },
              { value: 'password', text: 'Mit Passwort', hint: 'Dazu immer ein Code aus einer App' },
            ]} />
            {#if how === 'password'}
              <Field label="Passwort" type="password" autocomplete="new-password" hint="Mindestens 12 Zeichen. Ein kurzer Satz lässt sich gut merken." bind:value={password} error={task.field('password')} />
            {/if}
          {:else if link.kind === 'first_admin'}
            <Note icon="key" title="Admins melden sich nur mit Passkey an">Mit Gesicht, Finger oder Gerätecode. Ein Passwort gibt es für dieses Konto nicht.</Note>
          {:else}
            <Note icon="key" title="Du meldest dich mit einem Passkey an">Mit Gesicht, Finger oder Gerätecode. Ein Passwort brauchst du nicht.</Note>
          {/if}
        </Form>
        <p class="soft center">{link.kind === 'first_admin' ? 'Danach fragen wir nach einem zweiten Gerät, damit du dich nicht aussperrst.' : 'Danach bekommst du Ersatzcodes, falls ein Gerät verloren geht.'}</p>
      {/snippet}
    </Loaded>
  {:else if step === 'mail'}
    <Note icon="mail" title={email}>Dorthin haben wir gerade einen Code geschickt.</Note>
    <Form {task} action="Code bestätigen" submit={async () => { await api('POST', '/api/register/mail-code', { flow, code }); await login(); }}>
      <CodeField label="Code aus der Mail" bind:value={code} error={task.field('code')} />
    </Form>
    <Button look="plain" onclick={() => (step = 'form')}>Adresse ändern</Button>
  {:else if step === 'login'}
    <Form {task} submit={login} action={how === 'passkey' ? 'Passkey anlegen' : 'Passwort festlegen'} icon={how === 'passkey' ? 'key' : undefined}>
      {#if how === 'password'}
        <Field label="Passwort" type="password" autocomplete="new-password" bind:value={password} error={task.field('password')} />
      {:else}
        <p>Dein Gerät fragt gleich nach Gesicht, Finger oder Gerätecode.</p>
      {/if}
    </Form>
  {:else if step === 'app' && totp}
    <PasswordSetup {totp} confirm={async (code) => arrived(await api('POST', '/api/register/password/confirm', { flow, code }))} />
  {:else if step === 'codes'}
    <RecoveryCodes {codes} onkept={() => signedIn('/')} />
  {:else if step === 'second'}
    <p>Lege jetzt noch einen Passkey auf einem zweiten Gerät an, zum Beispiel auf dem Handy oder einem Sicherheitsschlüssel. Geht das eine verloren, kommst du mit dem anderen hinein.</p>
    <Form {task} submit={async () => { await addPasskey(); await signedIn('/'); }} action="Zweiten Passkey anlegen" icon="key">
      {#snippet after()}<Button onclick={() => signedIn('/')}>Später</Button>{/snippet}
    </Form>
    <p class="soft center">Später geht es unter „Konto“. Sind alle Passkeys weg, hilft ein neuer Link vom Server.</p>
  {/if}
</Page>

<style>
  .center { text-align: center; }
</style>
