<script lang="ts">
  import { api } from '../account/api';
  import { goOver, loadSession, session } from '../account/session.svelte';
  import { count } from '../account/format';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Progress from '../ui/Progress.svelte';
  import Row from '../ui/Row.svelte';
  import Sheet from '../ui/Sheet.svelte';

  interface Address { current: string; previous: string[]; can_switch_off: boolean; moved: number; total: number }

  const task = new Task(), switching = new Task();
  let address = $state(''), confirming = $state(false), reminded = $state<number>();

  const host = (origin: string) => new URL(origin).host;

  async function begin(reload: () => Promise<void>) {
    await api('POST', '/api/admin/address', { address });
    address = '';
    // From now on this is the old address: next comes the way over.
    await Promise.all([reload(), loadSession()]);
  }
</script>

<Page title="Adresse umziehen" back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded load={() => api<Address>('GET', '/api/admin/address')}>
    {#snippet children(data, reload)}
      {const missing = $derived(data.total - data.moved)}
      <ul>
        {#each data.previous as origin (origin)}<Row icon="home" title={host(origin)} text="Alte Adresse, läuft weiter" />{/each}
        <Row icon="link" title={host(data.current)} text={data.previous.length ? 'Neue Adresse' : 'Aktuelle Adresse'} />
      </ul>
      {#if data.previous.length}
        <Progress label="Umgezogen" text="{data.moved.toLocaleString('de-DE')} von {count(data.total, 'Konto', 'Konten')}" value={data.moved} max={data.total} />
        {#if session.me?.moved_to}
          <Note icon="key" title="Beginne mit deinem eigenen Konto">Lege an der neuen Adresse einen Passkey an. Den Rest des Umzugs machst du danach dort.</Note>
        {:else if missing}
          <Note icon="key" title="Alte Adresse noch behalten">{missing === 1 ? 'Ein Konto hat' : `${missing.toLocaleString('de-DE')} Konten haben`} noch keinen neuen Passkey. Wer die alte Adresse öffnet, wird hinübergebracht.</Note>
        {:else}
          <Note icon="check">Alle sind umgezogen. Du kannst die alte Adresse abschalten.</Note>
        {/if}
        {#if task.message}<Note alert>{task.message}</Note>{/if}
        {#if session.me?.moved_to}
          <Button look="main" disabled={task.busy} onclick={() => task.run(goOver)}>Zur neuen Adresse</Button>
        {:else}
          {#if missing}
            <Button look="main" icon="mail" disabled={task.busy} onclick={() => task.run(async () => { reminded = undefined; reminded = (await api<{ reminded: number }>('POST', '/api/admin/address/remind', {})).reminded; })}>{missing === 1 ? 'Per Mail erinnern' : `Die ${missing.toLocaleString('de-DE')} erinnern`}</Button>
            <p class="soft center" role="status">{reminded === undefined ? '' : `${count(reminded, 'Mail ist', 'Mails sind')} unterwegs.`}</p>
            <Button icon="refresh" onclick={() => task.run(reload)}>Erneut prüfen</Button>
          {/if}
          <Button disabled={!data.can_switch_off} onclick={() => { switching.clear(); confirming = true; }}>Alte Adresse abschalten</Button>
          {#if !data.can_switch_off}<p class="soft center">Geht erst, wenn du selbst an der neuen Adresse einen Passkey hast.</p>{/if}
        {/if}
        <Sheet title="Alte Adresse abschalten?" bind:open={confirming}>
          <p>{missing ? `${missing === 1 ? 'Ein Konto ist' : `${missing.toLocaleString('de-DE')} Konten sind`} noch nicht umgezogen und ${missing === 1 ? 'braucht' : 'brauchen'} danach einen Ersatzcode oder einen neuen Link von dir. ` : ''}Links mit der alten Adresse gehen danach nicht mehr. Kündige die alte Domain erst nach diesem Schritt.</p>
          <Form task={switching} danger action="Alte Adresse abschalten" submit={async () => { await api('POST', '/api/admin/address/switch-off', { confirm: true }); await reload(); confirming = false; }} />
        </Sheet>
      {:else}
        <Note icon="server" title="Zuerst die neue Adresse einrichten">Sie muss mit HTTPS schon zu diesem Server führen. Die alte läuft während des Umzugs weiter.</Note>
        <Form {task} submit={() => begin(reload)} action="Umzug beginnen">
          <Field label="Neue Adresse" type="url" placeholder="https://routen.example.org" bind:value={address} error={task.field('address')} />
        </Form>
        <p class="soft">Passkeys gehören fest zu einer Adresse. Alle Konten legen beim ersten Besuch mit einem Tipp einen neuen an.</p>
      {/if}
    {/snippet}
  </Loaded>
</Page>

<style>
  .center { text-align: center; }
  p:empty { display: none; }
</style>
