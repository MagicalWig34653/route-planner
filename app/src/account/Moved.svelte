<script lang="ts">
  // Somebody signed in opens the old address.
  import Button from '../ui/Button.svelte';
  import Note from '../ui/Note.svelte';
  import { api } from './api';
  import { Task } from './task.svelte';

  let { to }: { to: string } = $props();
  const task = new Task();

  async function goOver() {
    const { url } = await api<{ url: string }>('POST', '/api/move', {});
    window.location.assign(url);
  }
</script>

<aside aria-label="Umzug">
  <p><b>Wir sind umgezogen.</b> Die neue Adresse ist {new URL(to).host}. Du bleibst angemeldet, alles ist schon da.</p>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  <Button look="main" disabled={task.busy} onclick={() => task.run(goOver)}>Zur neuen Adresse</Button>
</aside>

<style>
  aside { position: fixed; z-index: 11; left: 0.8rem; right: 0.8rem; bottom: calc(0.8rem + env(safe-area-inset-bottom)); max-width: 28rem; margin: 0 auto; display: grid; gap: 0.8rem; padding: 1rem; background: var(--surface); border-radius: var(--radius-pill); box-shadow: var(--shadow-sheet); }
</style>
