<script lang="ts">
  // Behind an invitation link.
  import { api, ApiError } from '../account/api';
  import { session } from '../account/session.svelte';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { navigate } from '../ui/views.svelte';
  import type { Group } from './api';
  import { members } from './words';

  let { token }: { token: string } = $props();
  const task = new Task();

  async function look() {
    try {
      return await api<Group>('POST', '/api/group-link/open', { token });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) throw new ApiError('Dieser Link gilt nicht mehr. Frag nach einem neuen.', 'not_found', 404);
      throw error;
    }
  }
  const join = () => task.run(async () => {
    const { id } = await api<{ id: number }>('POST', '/api/group-link/join', { token });
    navigate(`/group#id=${id}`);
  });
</script>

<Page title="Einladung in eine Gruppe" need="account" back={{ path: '/', text: 'Karte' }} intro={session.me === null ? 'Jemand lädt dich in eine Gruppe ein.' : undefined}>
  <Loaded load={look}>
    {#snippet children(group)}
      <h2>{group.name}</h2>
      {#if group.description}<p class="text">{group.description}</p>{/if}
      <p class="soft">{members(group.members)}</p>
      {#if group.role}
        <p>Du bist schon dabei.</p>
        <Button look="main" onclick={() => navigate(`/group#id=${group.id}`)}>Zur Gruppe</Button>
      {:else}
        <p>Wer in der Gruppe ist, sieht deinen Namen.</p>
        {#if task.message}<Note alert>{task.message}</Note>{/if}
        <Button look="main" disabled={task.busy} onclick={join}>Beitreten</Button>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<style>
  .text { white-space: pre-line; overflow-wrap: anywhere; }
  h2 { overflow-wrap: anywhere; }
</style>
