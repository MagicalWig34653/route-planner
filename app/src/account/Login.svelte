<script lang="ts">
  import CountryCredit from '../legal/CountryCredit.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { api } from './api';
  import CodeField from './CodeField.svelte';
  import { country } from './format';
  import { answerWithPasskey } from './passkeys';
  import { session, signedIn } from './session.svelte';
  import { Task } from './task.svelte';

  interface Server { registration: 'open' | 'invite'; password_allowed: boolean; needs_setup: boolean; moved_to: string | null; moved_from: string | null }
  interface SentCode { to: string; reason: 'country' | 'failures'; country: string }
  type Step = 'start' | 'code' | 'spare' | 'mail' | 'recovery' | 'forgot' | 'register' | 'sent';

  const TITLES: Record<Step, string> = {
    start: 'Anmelden', code: 'Code aus deiner App', spare: 'Ersatzcode benutzen', mail: 'Bist du das?', recovery: 'Mit Ersatzcode anmelden',
    forgot: 'Neues Passwort', register: 'Konto anlegen', sent: 'Schau in deine Mails',
  };
  const INTROS: Partial<Record<Step, string>> = {
    start: 'Damit deine Routen gesichert und auf allen Geräten da sind.',
    code: 'Öffne deine Passwort-App und tippe den Code für den Routenplaner ab.',
    spare: 'Er ersetzt den Code aus der App und gilt einmal.',
    recovery: 'Wenn dein Gerät mit dem Passkey weg ist. Danach legst du einen neuen an.',
    forgot: 'Wir schicken dir einen Link, mit dem du ein neues wählst.',
    register: 'Wir schicken dir einen Link, um deine Adresse zu bestätigen.',
  };

  const passkey = new Task(), task = new Task();
  let step = $state<Step>('start');
  let email = $state(''), password = $state(''), code = $state('');
  let sent = $state<SentCode>(), resent = $state(false);
  let flow = '';

  function go(to: Step) {
    code = '';
    resent = false;
    task.clear();
    passkey.clear();
    step = to;
  }

  async function enterPassword() {
    ({ flow } = await api<{ flow: string }>('POST', '/api/login/password', { email, password }));
    go('code');
  }

  async function enterCode() {
    const { mail } = await api<{ mail?: SentCode }>('POST', '/api/login/code', { flow, code });
    if (!mail) return signedIn();
    sent = mail;
    go('mail');
  }

  const enterMailCode = () => api('POST', '/api/login/mail-code', { flow, code }).then(() => signedIn());

  async function sendAgain() {
    resent = false;
    await api('POST', '/api/login/mail-code/resend', { flow });
    resent = true;
  }

  const ask = (path: string) => async () => {
    await api('POST', path, { email });
    go('sent');
  };
</script>

<Page title={TITLES[step]} intro={INTROS[step]}>
  {#if step === 'start'}
    {#if session.me}<Note icon="check">Du bist als {session.me.user.name} angemeldet.</Note>{/if}
    <Loaded load={() => api<Server>('GET', '/api/server')}>
      {#snippet children(server)}
        {#if server.needs_setup}
          <Note icon="server" title="Dieser Server ist noch nicht eingerichtet">Wer ihn betreibt, öffnet den Link, den das Einrichtungsskript zum Schluss zeigt. Damit entsteht das erste Konto.</Note>
        {:else}
          {#if server.moved_to}
            <Note icon="home" title="Wir sind umgezogen">Die neue Adresse ist {new URL(server.moved_to).host}. Melde dich hier noch einmal an, dann bringen wir dich hinüber.</Note>
          {:else if server.moved_from}
            <Note icon="home" title="Wir sind umgezogen">Hast du hier noch keinen Passkey? <a href="{server.moved_from}/login">Melde dich einmal an der alten Adresse an</a>, dann bekommst du einen neuen.</Note>
          {/if}
          <div class="main">
            {#if passkey.message}<Note alert>{passkey.message}</Note>{/if}
            <Button look="main" icon="key" disabled={passkey.busy} onclick={() => passkey.run(() => answerWithPasskey('/api/login/passkey').then(() => signedIn()))}>Mit Passkey anmelden</Button>
            <p class="soft">Mit Gesicht, Finger oder Gerätecode</p>
          </div>
          {#if server.password_allowed}
            <p class="or soft">oder mit Passwort</p>
            <Form {task} submit={enterPassword} action="Mit Passwort anmelden" look="quiet">
              <Field label="E-Mail" type="email" autocomplete="username" bind:value={email} />
              <Field label="Passwort" type="password" autocomplete="current-password" bind:value={password} />
            </Form>
          {/if}
          <div class="links">
            {#if server.password_allowed}<Button look="plain" onclick={() => go('forgot')}>Passwort vergessen?</Button>{/if}
            <Button look="plain" onclick={() => go('recovery')}>Kein Zugriff auf deinen Passkey?</Button>
            {#if server.registration === 'open'}<Button look="plain" onclick={() => go('register')}>Konto anlegen</Button>{/if}
          </div>
          {#if server.registration === 'invite'}<p class="soft center">Neue Konten gibt es hier mit einer Einladung.</p>{/if}
        {/if}
        <p class="soft center">Planen und Herunterladen geht auch ohne Konto.</p>
      {/snippet}
    </Loaded>
  {:else if step === 'code'}
    <Form {task} submit={enterCode} action="Anmelden">
      <CodeField label="Code" bind:value={code} />
      {#snippet after()}<Button onclick={() => go('spare')}>Ersatzcode benutzen</Button>{/snippet}
    </Form>
    <Note icon="key" title="Schneller mit Passkey">Dann brauchst du weder Passwort noch Code. Du kannst ihn nach der Anmeldung unter „Konto“ anlegen.</Note>
  {:else if step === 'spare'}
    <Form {task} submit={enterCode} action="Anmelden">
      <Field label="Ersatzcode" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={code} />
      {#snippet after()}<Button onclick={() => go('code')}>Code aus der App benutzen</Button>{/snippet}
    </Form>
  {:else if step === 'mail' && sent}
    <p>{sent.reason === 'country' ? `Du meldest dich zum ersten Mal von hier an (${country(sent.country)}).` : 'Vorher gab es mehrere falsche Versuche.'} Deshalb haben wir dir einen Code geschickt.</p>
    <Note icon="mail" title={sent.to}>Der Code gilt 10 Minuten.</Note>
    <Form {task} submit={enterMailCode} action="Code bestätigen">
      <CodeField label="Code aus der Mail" bind:value={code} />
      {#snippet after()}
        <Button disabled={task.busy} onclick={() => task.run(sendAgain)}>Neuen Code schicken</Button>
        <p class="soft center" role="status">{resent ? 'Neuer Code ist unterwegs.' : ''}</p>
      {/snippet}
    </Form>
    <Note icon="lock" title="Nicht du?">Dann kennt jemand dein Passwort. In der Mail steht, wie du es sofort änderst.</Note>
    {#if sent.reason === 'country'}<CountryCredit />{/if}
  {:else if step === 'recovery'}
    <Form {task} submit={() => api('POST', '/api/login/recovery', { email, code }).then(() => signedIn('/account'))} action="Anmelden">
      <Field label="E-Mail" type="email" autocomplete="username" bind:value={email} />
      <Field label="Ersatzcode" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={code} />
    </Form>
    <Note icon="lock" title="Kein Ersatzcode da?">Wer den Server betreibt, kann dir einen neuen Zugang geben. Meldest du dich mit Passwort an, gib den Ersatzcode dort statt des Codes aus der App ein.</Note>
  {:else if step === 'forgot'}
    <Form {task} submit={ask('/api/password-reset')} action="Link schicken" icon="mail">
      <Field label="E-Mail" type="email" autocomplete="username" bind:value={email} error={task.field('email')} />
    </Form>
  {:else if step === 'register'}
    <Form {task} submit={ask('/api/register/request')} action="Link schicken" icon="mail">
      <Field label="E-Mail" type="email" autocomplete="email" bind:value={email} error={task.field('email')} />
    </Form>
  {:else if step === 'sent'}
    <Note icon="mail" title={email}>Gibt es dort etwas zu tun, kommt gleich eine Mail mit einem Link. Nichts da? Sieh auch bei den unerwünschten Mails nach.</Note>
  {/if}
  {#if step !== 'start'}<Button look="plain" onclick={() => go('start')}>Zurück zum Anmelden</Button>{/if}
</Page>

<style>
  .main { display: grid; gap: 0.7rem; text-align: center; }
  .links { display: grid; justify-items: center; }
  .center { text-align: center; }
  .or { display: flex; align-items: center; gap: 0.8rem; }
  .or::before, .or::after { content: ''; flex: 1; height: 1px; background: var(--line); }
</style>
