<script lang="ts">
  // Asks somebody who is signed in to prove it again.
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { api } from './api';
  import CodeField from './CodeField.svelte';
  import { answerWithPasskey } from './passkeys';
  import { session } from './session.svelte';
  import { Task } from './task.svelte';

  let { answer }: { answer: (confirmed: boolean) => void } = $props();
  const task = new Task();
  let withPassword = $state(false);
  let password = $state(''), code = $state('');
  let open = $state(true);
  let confirmed = false;

  $effect(() => {
    if (!open) answer(confirmed);
  });

  async function prove(work: () => Promise<unknown>) {
    if (!(await task.run(work))) return;
    confirmed = true;
    open = false;
  }
</script>

<Sheet title="Bist du das?" bind:open>
  <p>Das ist eine wichtige Änderung. Bestätige kurz, dass du es bist.</p>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  {#if withPassword}
    <form onsubmit={(event) => { event.preventDefault(); prove(() => api('POST', '/api/account/confirm/password', { password, code })); }}>
      <input class="visually-hidden" type="email" autocomplete="username" value={session.me?.user.email} tabindex="-1" aria-hidden="true" readonly />
      <Field label="Passwort" type="password" autocomplete="current-password" required bind:value={password} />
      <CodeField label="Code aus deiner App" bind:value={code} />
      <Button look="main" type="submit" disabled={task.busy}>Bestätigen</Button>
    </form>
  {:else}
    <Button look="main" icon="key" disabled={task.busy} onclick={() => prove(() => answerWithPasskey('/api/account/confirm/passkey'))}>Mit Passkey bestätigen</Button>
    {#if !session.me?.user.is_admin}
      <Button look="plain" onclick={() => (withPassword = true)}>Mit Passwort bestätigen</Button>
    {/if}
  {/if}
</Sheet>

<style>
  form { display: grid; gap: 0.9rem; }
</style>
