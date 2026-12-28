<script lang="ts">
  // First step at the new address: signed in through the old one, now a passkey for this one.
  import Button from '../ui/Button.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { api } from './api';
  import { addPasskey } from './passkeys';
  import { loadSession, session, signedIn } from './session.svelte';
  import { Task } from './task.svelte';

  const task = new Task();

  async function arrive() {
    const code = window.location.hash.slice(1);
    // Works once: a reload must not try it again.
    history.replaceState(null, '', '/welcome');
    if (code) await api('POST', '/api/login/handover', { code });
    await loadSession();
    return true;
  }
</script>

<Page title="Wir sind umgezogen" intro="Die neue Adresse ist {window.location.host}.">
  <Loaded load={arrive}>
    {#snippet children()}
      {#if session.me}
        <p>Du bist schon als {session.me.user.name} angemeldet, deine Routen und Gruppen sind alle da.</p>
        <Note icon="key" title="Einmal neuer Passkey">Dein bisheriger gehört zur alten Adresse. Der neue ist mit einem Tipp angelegt.</Note>
        <Form {task} submit={async () => { await addPasskey(); await signedIn('/'); }} action="Neuen Passkey anlegen" icon="key">
          {#snippet after()}<Button onclick={() => signedIn('/')}>Später</Button>{/snippet}
        </Form>
        <p class="soft center">Bis dahin meldest du dich über die alte Adresse an.</p>
      {:else}
        <p>Melde dich an der alten Adresse noch einmal an, dann bringen wir dich hierher.</p>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<style>
  .center { text-align: center; }
</style>
