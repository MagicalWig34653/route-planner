<script module lang="ts">
  export interface Totp { secret: string; uri: string; qr_svg: string }
</script>

<script lang="ts">
  // The second half of a new password: the authenticator app.
  import Button from '../ui/Button.svelte';
  import Note from '../ui/Note.svelte';
  import CodeField from './CodeField.svelte';
  import { Task } from './task.svelte';

  let { totp, confirm }: { totp: Totp; confirm: (code: string) => Promise<unknown> } = $props();
  const task = new Task();
  let code = $state('');
</script>

<p>Zum Passwort gehört immer ein Code aus einer App, zum Beispiel „Passwörter“ auf dem iPhone, Google Authenticator oder 1Password.</p>
<div class="app">
  <img src="data:image/svg+xml,{encodeURIComponent(totp.qr_svg)}" alt="QR-Code für deine App" width="180" height="180" />
  <div>
    <p>Auf einem anderen Gerät: QR-Code scannen.</p>
    <p>Auf diesem Gerät: <a href={totp.uri}>In der App öffnen</a></p>
    <p class="soft">Oder diesen Schlüssel eintippen:<br /><code>{totp.secret.match(/.{1,4}/g)?.join(' ')}</code></p>
  </div>
</div>
<form onsubmit={(event) => { event.preventDefault(); task.run(() => confirm(code)); }}>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  <CodeField label="Code, den die App jetzt zeigt" bind:value={code} error={task.field('code')} />
  <Button look="main" type="submit" disabled={task.busy}>Code bestätigen</Button>
</form>

<style>
  .app { display: flex; flex-wrap: wrap; gap: 1rem; align-items: center; }
  .app div { flex: 1 1 12rem; display: grid; gap: 0.5rem; }
  img { background: #fff; border-radius: 0.6rem; padding: 0.3rem; }
  code { overflow-wrap: anywhere; font-size: 0.95rem; color: var(--ink); }
  a { font-weight: 700; }
  form { display: grid; gap: 0.9rem; }
</style>
