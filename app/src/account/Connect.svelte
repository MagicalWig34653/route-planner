<script lang="ts">
  // An assistant asks to be let in; its request is in the address of this page.
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import { api } from './api';
  import { ACCESS, type Access } from './connections';
  import { session } from './session.svelte';
  import { Task } from './task.svelte';

  type Question = { go_to: string } | { go_to?: undefined; name: string; returns_to: string; access: Access[] };

  const request = Object.fromEntries(new URLSearchParams(window.location.search));
  const task = new Task();
  let access = $state<Access>('read');

  /** Stays busy until the browser has left. */
  const leave = (to: string) => new Promise<never>(() => window.location.assign(to));

  async function ask() {
    const question = await api<Question>('POST', '/api/connections/check', { request });
    return question.go_to === undefined ? question : leave(question.go_to);
  }
  const answer = async (access: Access | null) => leave((await api<{ go_to: string }>('POST', '/api/connections', { request, access })).go_to);
</script>

<Page title="KI verbinden" need="account">
  <Loaded load={ask}>
    {#snippet children(question)}
      <p><b>{question.name}</b> möchte in dein Konto <b>{session.me!.user.name}</b>. Danach geht es zurück zu <b>{question.returns_to}</b>.</p>
      <Form {task} action="Verbinden" submit={() => answer(access)}>
        <Choice label="Was darf sie?" bind:value={access} options={question.access.map((value) => ({ value, ...ACCESS[value] }))} />
        <Note icon="warning" title="Nur, wenn du das gerade selbst begonnen hast">Den Namen hat sich die KI selbst gegeben. Was sie nachschlägt, geht an ihren Anbieter, auch wo deine Routen beginnen und enden.</Note>
        {#snippet after()}
          <Button disabled={task.busy} onclick={() => task.run(() => answer(null))}>Ablehnen</Button>
        {/snippet}
      </Form>
      <p class="soft">Unter „Konto“ kannst du die Verbindung jederzeit trennen.</p>
    {/snippet}
  </Loaded>
</Page>
